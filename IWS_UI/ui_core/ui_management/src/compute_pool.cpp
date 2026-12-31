#include "iws_ui/management/compute_pool.h"

#include <SDL3/SDL.h>

#include <algorithm>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <map>
#include <mutex>
#include <thread>
#include <unordered_map>

#include "iws_ui/core/log.h"
#include "iws_ui/core/strings.h"
#include "iws_ui/management/compute_protocol.h"

namespace iws::ui::management {
namespace {

using Clock = std::chrono::steady_clock;
constexpr std::chrono::milliseconds kPollSlice{20};
constexpr int kWriteTimeoutMs = 30000;

struct PendingCall {
  std::mutex mu;
  std::condition_variable cv;
  bool done = false;
  bool ok = false;
  core::json::Value result;
  core::Error error;

  void complete_ok(const core::json::Value& value) {
    {
      std::lock_guard<std::mutex> lock(mu);
      ok = true;
      result = value;
      done = true;
    }
    cv.notify_all();
  }

  void complete_error(core::Error failure) {
    {
      std::lock_guard<std::mutex> lock(mu);
      ok = false;
      error = std::move(failure);
      done = true;
    }
    cv.notify_all();
  }
};

} // namespace

struct ComputePool::Impl {
  struct Process {
    ComputeProcessSpec spec;
    std::vector<std::string> worker_ids;

    // Protected by Impl::mu_.
    SDL_Process* process = nullptr;
    SDL_IOStream* input = nullptr;   // parent -> child stdin
    SDL_IOStream* output = nullptr;  // child stdout -> parent
    std::thread reader;
    bool running = false;
    bool gave_up = false;
    int restarts = 0;
    std::int64_t pid = 0;

    std::atomic<bool> stop_reader{false};
    std::atomic<bool> closing{false};

    std::mutex pending_mu;
    std::map<std::int64_t, std::shared_ptr<PendingCall>> pending;

    std::mutex write_mu;
    std::mutex start_mu;
  };

  mutable std::mutex mu;
  std::vector<std::unique_ptr<Process>> processes;
  std::unordered_map<std::string, Process*> routes;
  bool shutting_down = false;

  std::atomic<std::int64_t> next_id{1};
  std::atomic<std::uint64_t> requests{0};
  std::atomic<std::uint64_t> failures{0};
  std::atomic<std::uint64_t> timeouts{0};
  std::atomic<std::uint64_t> restarts{0};

  std::mutex callback_mu;
  std::function<void(std::string_view, const core::json::Value&)> event_callback;

  // ---- writing -----------------------------------------------------------
  bool write_line(Process& p, const std::string& line, int timeout_ms) {
    if (!p.input) return false;
    std::string data = line;
    data.push_back('\n');
    const auto deadline = Clock::now() + std::chrono::milliseconds(timeout_ms > 0 ? timeout_ms : kWriteTimeoutMs);
    std::lock_guard<std::mutex> lock(p.write_mu);
    size_t offset = 0;
    while (offset < data.size()) {
      const size_t written = SDL_WriteIO(p.input, data.data() + offset, data.size() - offset);
      if (written > 0) {
        offset += written;
        continue;
      }
      const SDL_IOStatus status = SDL_GetIOStatus(p.input);
      if (status != SDL_IO_STATUS_NOT_READY && status != SDL_IO_STATUS_ERROR) return false;
      if (Clock::now() >= deadline) return false;
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    // Small writes are buffered inside the SDL iostream; flush (retrying while the pipe is full).
    while (!SDL_FlushIO(p.input)) {
      const SDL_IOStatus status = SDL_GetIOStatus(p.input);
      if (status != SDL_IO_STATUS_NOT_READY && status != SDL_IO_STATUS_ERROR) return false;
      if (Clock::now() >= deadline) return false;
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    return true;
  }

  // ---- reading -----------------------------------------------------------
  void handle_line(Process& p, const std::string& line) {
    ComputeMessage message = decode(line);
    switch (message.kind) {
      case ComputeMessage::Kind::Reply: {
        std::shared_ptr<PendingCall> pending;
        {
          std::lock_guard<std::mutex> lock(p.pending_mu);
          auto it = p.pending.find(message.id);
          if (it != p.pending.end()) {
            pending = it->second;
            p.pending.erase(it);
          }
        }
        if (!pending) return;
        if (message.ok) {
          pending->complete_ok(message.result);
        } else {
          pending->complete_error(message.error);
        }
        return;
      }
      case ComputeMessage::Kind::Event: {
        std::function<void(std::string_view, const core::json::Value&)> callback;
        {
          std::lock_guard<std::mutex> lock(callback_mu);
          callback = event_callback;
        }
        if (callback) callback(message.event, message.data);
        return;
      }
      case ComputeMessage::Kind::Request:
      case ComputeMessage::Kind::Invalid:
        IWS_LOG_DEBUG("compute '%s': ignoring unexpected line: %s", p.spec.name.c_str(),
                      message.parse_error.empty() ? line.c_str() : message.parse_error.c_str());
        return;
    }
  }

  void reader_loop(Process* p) {
    std::string buffer;
    char chunk[4096];
    for (;;) {
      const size_t read = p->output ? SDL_ReadIO(p->output, chunk, sizeof(chunk)) : 0;
      if (read > 0) {
        buffer.append(chunk, read);
        size_t newline = 0;
        while ((newline = buffer.find('\n')) != std::string::npos) {
          std::string line = buffer.substr(0, newline);
          buffer.erase(0, newline + 1);
          if (!line.empty() && line.back() == '\r') line.pop_back();
          if (!line.empty()) handle_line(*p, line);
        }
        if (buffer.size() > kComputeMaxLineBytes) {
          IWS_LOG_WARN("compute '%s': line exceeded %zu bytes; dropped", p->spec.name.c_str(),
                       kComputeMaxLineBytes);
          buffer.clear();
        }
        continue;
      }
      const SDL_IOStatus status = p->output ? SDL_GetIOStatus(p->output) : SDL_IO_STATUS_EOF;
      if (status == SDL_IO_STATUS_EOF) break;
      if (p->stop_reader.load()) break;
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }

    // The process ended: fail everything still waiting.
    std::map<std::int64_t, std::shared_ptr<PendingCall>> pending;
    {
      std::lock_guard<std::mutex> lock(p->pending_mu);
      pending.swap(p->pending);
    }
    for (auto& [id, call] : pending) {
      (void)id;
      call->complete_error(core::Error{"UI_COMPUTE_CLOSED", "compute process exited before reply", 0});
    }
    {
      std::lock_guard<std::mutex> lock(mu);
      p->running = false;
      if (!p->closing.load()) {
        if (p->restarts < p->spec.max_restarts) {
          ++p->restarts;
          ++restarts;
          IWS_LOG_WARN("compute '%s' exited unexpectedly; restart %d/%d", p->spec.name.c_str(),
                       p->restarts, p->spec.max_restarts);
        } else {
          p->gave_up = true;
          IWS_LOG_ERROR("compute '%s' exited unexpectedly; restart limit reached",
                        p->spec.name.c_str());
        }
      } else {
        p->gave_up = true;
      }
    }
  }

  // ---- request/reply -----------------------------------------------------
  core::Result<core::json::Value> send_sync(Process& p, const std::string& method,
                                            const core::json::Value& params, int timeout_ms,
                                            const core::StopToken& stop) {
    auto pending = std::make_shared<PendingCall>();
    const std::int64_t id = next_id.fetch_add(1);
    {
      std::lock_guard<std::mutex> lock(p.pending_mu);
      p.pending.emplace(id, pending);
    }
    const std::string line = encode_request(id, method, params);
    if (!write_line(p, line, timeout_ms > 0 ? timeout_ms : kWriteTimeoutMs)) {
      {
        std::lock_guard<std::mutex> lock(p.pending_mu);
        p.pending.erase(id);
      }
      return core::Error{"UI_COMPUTE_CLOSED", "cannot write to compute process", 0};
    }

    const auto deadline =
        timeout_ms > 0 ? Clock::now() + std::chrono::milliseconds(timeout_ms) : Clock::time_point::max();
    std::unique_lock<std::mutex> lock(pending->mu);
    for (;;) {
      if (pending->done) break;
      if (stop && stop->stop.load()) {
        lock.unlock();
        {
          std::lock_guard<std::mutex> map_lock(p.pending_mu);
          p.pending.erase(id);
        }
        return core::Error{"UI_REQUEST_CANCELLED", "compute request cancelled", 0};
      }
      if (timeout_ms > 0 && Clock::now() >= deadline) {
        lock.unlock();
        {
          std::lock_guard<std::mutex> map_lock(p.pending_mu);
          p.pending.erase(id);
        }
        ++timeouts;
        return core::Error{"UI_COMPUTE_TIMEOUT", "compute process did not reply in time", 0};
      }
      const auto slice = timeout_ms > 0 ? std::min<std::chrono::milliseconds>(
                                              kPollSlice, std::chrono::duration_cast<std::chrono::milliseconds>(
                                                              deadline - Clock::now()))
                                        : kPollSlice;
      pending->cv.wait_for(lock, slice, [&] { return pending->done; });
    }
    if (pending->ok) return pending->result;
    return pending->error;
  }

  // ---- process lifecycle -------------------------------------------------
  Process* route_for(std::string_view worker) const {
    std::lock_guard<std::mutex> lock(mu);
    auto it = routes.find(std::string(worker));
    return it == routes.end() ? nullptr : it->second;
  }

  bool start_process(Process& p, int timeout_ms) {
    std::lock_guard<std::mutex> start_lock(p.start_mu);
    {
      std::lock_guard<std::mutex> lock(mu);
      if (p.running) return true;
      if (p.gave_up || shutting_down) return false;
      if (!std::filesystem::exists(p.spec.executable)) {
        p.gave_up = true;
        IWS_LOG_ERROR("compute '%s': executable not found: %s", p.spec.name.c_str(),
                      core::path_to_utf8(p.spec.executable).c_str());
        return false;
      }
    }

    std::vector<std::string> args;
    args.reserve(1 + p.spec.args.size());
    args.push_back(core::path_to_utf8(p.spec.executable));
    for (const auto& arg : p.spec.args) args.push_back(arg);
    std::vector<const char*> argv;
    argv.reserve(args.size() + 1);
    for (const auto& arg : args) argv.push_back(arg.c_str());
    argv.push_back(nullptr);

    SDL_Process* process = SDL_CreateProcess(argv.data(), true);
    if (!process) {
      IWS_LOG_ERROR("compute '%s': SDL_CreateProcess failed: %s", p.spec.name.c_str(),
                    SDL_GetError());
      std::lock_guard<std::mutex> lock(mu);
      p.gave_up = true;
      return false;
    }
    SDL_IOStream* input = SDL_GetProcessInput(process);
    SDL_IOStream* output = SDL_GetProcessOutput(process);
    if (!input || !output) {
      IWS_LOG_ERROR("compute '%s': process pipes unavailable: %s", p.spec.name.c_str(),
                    SDL_GetError());
      SDL_DestroyProcess(process);
      std::lock_guard<std::mutex> lock(mu);
      p.gave_up = true;
      return false;
    }

    std::int64_t pid = 0;
    if (SDL_PropertiesID props = SDL_GetProcessProperties(process)) {
      pid = SDL_GetNumberProperty(props, SDL_PROP_PROCESS_PID_NUMBER, 0);
    }
    {
      std::lock_guard<std::mutex> lock(mu);
      p.process = process;
      p.input = input;
      p.output = output;
      p.pid = pid;
      p.running = true;
      p.stop_reader.store(false);
      p.closing.store(false);
      p.reader = std::thread([this, &p]() { reader_loop(&p); });
    }
    IWS_LOG_INFO("compute '%s' started (pid %lld): %s", p.spec.name.c_str(),
                 static_cast<long long>(pid), core::path_to_utf8(p.spec.executable).c_str());

    // hello handshake: protocol version and worker list
    auto hello = send_sync(p, "hello", core::json::Value::object(), timeout_ms, nullptr);
    if (!hello.ok()) {
      IWS_LOG_ERROR("compute '%s': hello failed: %s (%s)", p.spec.name.c_str(),
                    hello.error().code.c_str(), hello.error().message.c_str());
      stop_process_now(p);
      std::lock_guard<std::mutex> lock(mu);
      p.gave_up = true;
      return false;
    }
    const core::json::Value* protocol = hello->find("protocol");
    if (!protocol || protocol->as_int() != kComputeProtocolVersion) {
      IWS_LOG_ERROR("compute '%s': protocol mismatch (expected %d, got %lld)", p.spec.name.c_str(),
                    kComputeProtocolVersion,
                    static_cast<long long>(protocol ? protocol->as_int() : -1));
      stop_process_now(p);
      std::lock_guard<std::mutex> lock(mu);
      p.gave_up = true;
      return false;
    }
    return true;
  }

  // Stops the current process handle without joining/destroying the Process object.
  void stop_process_now(Process& p) {
    p.closing.store(true);
    if (p.process) {
      write_line(p, encode_request(0, "shutdown", core::json::Value::object()), 500);
      bool exited = false;
      for (int i = 0; i < 150; ++i) { // up to 1.5 s
        if (SDL_WaitProcess(p.process, false, nullptr)) {
          exited = true;
          break;
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(10));
      }
      if (!exited) {
        SDL_KillProcess(p.process, true);
        SDL_WaitProcess(p.process, true, nullptr);
      }
    }
    p.stop_reader.store(true);
    if (p.reader.joinable()) p.reader.join();
    if (p.process) SDL_DestroyProcess(p.process);
    std::lock_guard<std::mutex> lock(mu);
    p.process = nullptr;
    p.input = nullptr;
    p.output = nullptr;
    p.running = false;
    p.pid = 0;
  }
};

ComputePool::ComputePool() : impl_(std::make_unique<Impl>()) {}

ComputePool::~ComputePool() { shutdown(); }

void ComputePool::add_process(ComputeProcessSpec spec) {
  auto process = std::make_unique<Impl::Process>();
  process->spec = std::move(spec);
  process->worker_ids = process->spec.worker_ids.empty()
                            ? std::vector<std::string>{process->spec.name}
                            : process->spec.worker_ids;
  std::lock_guard<std::mutex> lock(impl_->mu);
  Impl::Process* raw = process.get();
  for (const auto& worker : raw->worker_ids) impl_->routes[worker] = raw;
  impl_->processes.push_back(std::move(process));
}

bool ComputePool::start_all() {
  bool any = false;
  std::vector<Impl::Process*> processes;
  {
    std::lock_guard<std::mutex> lock(impl_->mu);
    for (auto& process : impl_->processes) processes.push_back(process.get());
  }
  for (Impl::Process* process : processes) {
    if (impl_->start_process(*process, process->spec.startup_timeout_ms)) any = true;
  }
  return any;
}

void ComputePool::shutdown() {
  std::vector<Impl::Process*> processes;
  {
    std::lock_guard<std::mutex> lock(impl_->mu);
    if (impl_->shutting_down) return;
    impl_->shutting_down = true;
    for (auto& process : impl_->processes) processes.push_back(process.get());
  }
  for (Impl::Process* process : processes) {
    impl_->stop_process_now(*process);
  }
}

bool ComputePool::available() const {
  std::lock_guard<std::mutex> lock(impl_->mu);
  return !impl_->processes.empty();
}

bool ComputePool::has_worker(std::string_view worker) const {
  return impl_->route_for(worker) != nullptr;
}

core::Result<core::json::Value> ComputePool::call(const ComputeCallOptions& options,
                                                  const core::StopToken& stop) {
  ++impl_->requests;
  Impl::Process* process = impl_->route_for(options.worker);
  if (!process) {
    ++impl_->failures;
    return core::Error{"UI_COMPUTE_UNAVAILABLE",
                       "no compute process is configured for worker '" + options.worker + "'", 0};
  }
  if (!impl_->start_process(*process, process->spec.startup_timeout_ms)) {
    ++impl_->failures;
    return core::Error{"UI_COMPUTE_UNAVAILABLE",
                       "compute process '" + process->spec.name + "' is not available", 0};
  }
  auto result = impl_->send_sync(*process, options.method, options.params, options.timeout_ms, stop);
  if (!result.ok()) ++impl_->failures;
  return result;
}

std::vector<ComputePool::ProcessStatus> ComputePool::status() const {
  std::vector<ProcessStatus> out;
  std::lock_guard<std::mutex> lock(impl_->mu);
  for (const auto& process : impl_->processes) {
    ProcessStatus item;
    item.name = process->spec.name;
    item.running = process->running;
    item.gave_up = process->gave_up;
    item.restarts = process->restarts;
    item.pid = process->pid;
    item.worker_ids = process->worker_ids;
    out.push_back(std::move(item));
  }
  return out;
}

ComputePool::Stats ComputePool::stats() const {
  Stats stats;
  stats.requests = impl_->requests.load();
  stats.failures = impl_->failures.load();
  stats.timeouts = impl_->timeouts.load();
  stats.restarts = impl_->restarts.load();
  return stats;
}

void ComputePool::set_event_callback(
    std::function<void(std::string_view, const core::json::Value&)> callback) {
  std::lock_guard<std::mutex> lock(impl_->callback_mu);
  impl_->event_callback = std::move(callback);
}

} // namespace iws::ui::management
