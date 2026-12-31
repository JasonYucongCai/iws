#include "iws_ui/compute/worker_host.h"

#include <cstdio>
#include <iostream>

#include "iws_ui/core/log.h"
#include "iws_ui/management/compute_protocol.h"

#if defined(_WIN32)
#include <process.h>
#else
#include <unistd.h>
#endif

namespace iws::ui::compute {
namespace {

std::int64_t current_process_id() {
#if defined(_WIN32)
  return static_cast<std::int64_t>(_getpid());
#else
  return static_cast<std::int64_t>(getpid());
#endif
}

core::json::Value methods_json(const std::vector<std::string>& methods) {
  core::json::Value list = core::json::Value::array();
  for (const auto& method : methods) list.push_back(core::json::Value(method));
  return list;
}

} // namespace

WorkerHost::WorkerHost(std::vector<std::unique_ptr<ComputeWorker>> workers, int threads)
    : workers_(std::move(workers)), threads_(threads < 1 ? 1 : threads) {}

WorkerHost::~WorkerHost() {
  if (!pool_.empty()) {
    {
      std::lock_guard<std::mutex> lock(queue_mu_);
      pool_stop_ = true;
    }
    queue_cv_.notify_all();
    for (auto& thread : pool_) {
      if (thread.joinable()) thread.join();
    }
    pool_.clear();
  }
}

void WorkerHost::start(const std::vector<std::string>& args) {
  if (started_.exchange(true)) return;
  for (auto& worker : workers_) {
    if (worker) worker->on_start(args);
  }
}

std::vector<std::string> WorkerHost::worker_ids() const {
  std::vector<std::string> ids;
  for (const auto& worker : workers_) {
    if (worker) ids.emplace_back(worker->id());
  }
  return ids;
}

std::vector<std::string> WorkerHost::methods_for(std::string_view worker) const {
  for (const auto& item : workers_) {
    if (item && item->id() == worker) return item->methods();
  }
  return {};
}

core::json::Value WorkerHost::hello_result() const {
  core::json::Value result = core::json::Value::object();
  result.set("protocol", static_cast<std::int64_t>(management::kComputeProtocolVersion));
  result.set("pid", current_process_id());
  result.set("version", std::string(IWS_UI_VERSION));
  core::json::Value workers = core::json::Value::array();
  for (const auto& worker : workers_) {
    if (!worker) continue;
    core::json::Value item = core::json::Value::object();
    item.set("id", std::string(worker->id()));
    item.set("methods", methods_json(worker->methods()));
    workers.push_back(std::move(item));
  }
  result.set("workers", workers);
  return result;
}

core::Result<core::json::Value> WorkerHost::dispatch(std::string_view method,
                                                     const core::json::Value& params) {
  const size_t dot = method.find('.');
  if (dot == std::string_view::npos || dot == 0 || dot + 1 >= method.size()) {
    return core::Error{"UI_COMPUTE_UNKNOWN_METHOD",
                       "method must be '<worker>.<method>': " + std::string(method), 0};
  }
  const std::string_view worker_id = method.substr(0, dot);
  const std::string_view method_name = method.substr(dot + 1);
  for (auto& worker : workers_) {
    if (worker && worker->id() == worker_id) {
      try {
        return worker->handle(method_name, params);
      } catch (const std::exception& error) {
        return core::Error{"UI_COMPUTE_WORKER_EXCEPTION", error.what(), 0};
      } catch (...) {
        return core::Error{"UI_COMPUTE_WORKER_EXCEPTION", "worker threw an unknown exception", 0};
      }
    }
  }
  return core::Error{"UI_COMPUTE_UNKNOWN_WORKER", "no worker '" + std::string(worker_id) + "'", 0};
}

std::string WorkerHost::handle_request(std::string_view line) {
  management::ComputeMessage message = management::decode(line);
  if (message.kind != management::ComputeMessage::Kind::Request) {
    return {};
  }
  if (message.method == "hello") {
    return management::encode_result(message.id, hello_result());
  }
  if (message.method == "ping") {
    core::json::Value result = core::json::Value::object();
    result.set("pong", true);
    return management::encode_result(message.id, result);
  }
  if (message.method == "shutdown") {
    core::json::Value result = core::json::Value::object();
    result.set("shutdown", true);
    stop_requested_.store(true);
    return management::encode_result(message.id, result);
  }
  const auto result = dispatch(message.method, message.params);
  if (result.ok()) return management::encode_result(message.id, result.value());
  return management::encode_error(message.id, result.error());
}

void WorkerHost::write_line(const std::string& line) {
  std::lock_guard<std::mutex> lock(write_mu_);
  std::fwrite(line.data(), 1, line.size(), stdout);
  std::fputc('\n', stdout);
  std::fflush(stdout);
}

void WorkerHost::worker_pool_loop() {
  for (;;) {
    std::function<void()> task;
    {
      std::unique_lock<std::mutex> lock(queue_mu_);
      queue_cv_.wait(lock, [this] { return pool_stop_ || !queue_.empty(); });
      if (pool_stop_ && queue_.empty()) return;
      task = std::move(queue_.front());
      queue_.pop_front();
    }
    if (task) task();
  }
}

int WorkerHost::run() {
  pool_.reserve(static_cast<size_t>(threads_));
  for (int i = 0; i < threads_; ++i) {
    pool_.emplace_back([this]() { worker_pool_loop(); });
  }

  std::string line;
  while (!stop_requested_.load() && std::getline(std::cin, line)) {
    if (!line.empty() && line.back() == '\r') line.pop_back();
    if (line.empty()) continue;

    management::ComputeMessage message = management::decode(line);
    if (message.kind != management::ComputeMessage::Kind::Request) {
      IWS_LOG_DEBUG("compute host: ignoring non-request line: %s",
                    message.parse_error.empty() ? "(not a request)" : message.parse_error.c_str());
      if (message.kind == management::ComputeMessage::Kind::Invalid) {
        write_line(management::encode_error(0, core::Error{
                                                       "UI_COMPUTE_BAD_REQUEST",
                                                       message.parse_error.empty()
                                                           ? std::string("invalid request")
                                                           : message.parse_error,
                                                       0}));
      }
      continue;
    }

    if (message.method == "hello" || message.method == "ping" || message.method == "shutdown") {
      write_line(handle_request(line));
      continue;
    }

    const std::int64_t id = message.id;
    std::string method = message.method;
    core::json::Value params = std::move(message.params);
    {
      std::lock_guard<std::mutex> lock(queue_mu_);
      queue_.push_back([this, id, method = std::move(method), params = std::move(params)]() {
        const auto result = dispatch(method, params);
        if (result.ok()) {
          write_line(management::encode_result(id, result.value()));
        } else {
          write_line(management::encode_error(id, result.error()));
        }
      });
    }
    queue_cv_.notify_one();
  }

  {
    std::lock_guard<std::mutex> lock(queue_mu_);
    pool_stop_ = true;
  }
  queue_cv_.notify_all();
  for (auto& thread : pool_) {
    if (thread.joinable()) thread.join();
  }
  pool_.clear();
  for (auto& worker : workers_) {
    if (worker) worker->on_stop();
  }
  return 0;
}

} // namespace iws::ui::compute
