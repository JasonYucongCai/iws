#include "iws_ui/core/job_queue.h"

#include <algorithm>
#include <chrono>

namespace iws::core {

JobQueue::JobQueue(std::size_t workers) {
  if (workers == 0) {
    const unsigned hw = std::thread::hardware_concurrency();
    workers = std::clamp<std::size_t>(hw == 0 ? 2 : hw, 2, 8);
  }
  workers_.reserve(workers);
  for (std::size_t i = 0; i < workers; ++i) {
    workers_.emplace_back([this]() {
      for (;;) {
        Task task;
        {
          std::unique_lock<std::mutex> lock(queue_mu_);
          cv_.wait(lock, [this]() { return stopping_ || !queue_.empty(); });
          if (stopping_ && queue_.empty()) return;
          task = std::move(queue_.front());
          queue_.pop_front();
        }
        task();
      }
    });
  }
}

JobQueue::~JobQueue() { shutdown(); }

void JobQueue::enqueue(Task task) {
  {
    std::lock_guard<std::mutex> lock(queue_mu_);
    if (stopping_) return;
    queue_.push_back(std::move(task));
  }
  cv_.notify_one();
}

JobHandle<void> JobQueue::submit_void(std::function<Error(const StopToken&)> work,
                                      std::function<void(const Error&)> on_done) {
  auto token = std::make_shared<StopFlag>();
  auto done = std::make_shared<std::function<void(const Error&)>>(std::move(on_done));
  enqueue([this, work = std::move(work), done, token]() {
    Error result;
    try {
      result = work(token);
    } catch (const std::exception& e) {
      result = Error{"UI_JOB_EXCEPTION", e.what(), 0};
    } catch (...) {
      result = Error{"UI_JOB_EXCEPTION", "worker job threw an exception", 0};
    }
    auto completion = [done, result = std::move(result)]() mutable { (*done)(result); };
    std::lock_guard<std::mutex> lock(completion_mu_);
    completions_.push_back(std::move(completion));
  });
  return JobHandle<void>(token);
}

void JobQueue::drain_completions() {
  std::vector<std::function<void()>> local;
  {
    std::lock_guard<std::mutex> lock(completion_mu_);
    local.swap(completions_);
  }
  for (auto& fn : local) {
    if (fn) fn();
  }
}

bool JobQueue::has_pending() const {
  {
    std::lock_guard<std::mutex> lock(queue_mu_);
    if (!queue_.empty()) return true;
  }
  std::lock_guard<std::mutex> lock(completion_mu_);
  return !completions_.empty();
}

void JobQueue::shutdown() {
  {
    std::lock_guard<std::mutex> lock(queue_mu_);
    stopping_ = true;
  }
  cv_.notify_all();
  for (auto& worker : workers_) {
    if (worker.joinable()) worker.join();
  }
  workers_.clear();
}

double Timers::now_seconds() {
  return std::chrono::duration<double>(std::chrono::steady_clock::now().time_since_epoch()).count();
}

uint32_t Timers::every(double seconds, Callback cb) {
  Entry e;
  e.id = next_id_++;
  e.interval = seconds;
  e.due = now_seconds() + seconds;
  e.cb = std::move(cb);
  entries_.push_back(std::move(e));
  return entries_.back().id;
}

uint32_t Timers::after(double seconds, Callback cb) {
  Entry e;
  e.id = next_id_++;
  e.interval = 0.0;
  e.due = now_seconds() + seconds;
  e.cb = std::move(cb);
  entries_.push_back(std::move(e));
  return entries_.back().id;
}

void Timers::cancel(uint32_t id) {
  entries_.erase(std::remove_if(entries_.begin(), entries_.end(),
                                [id](const Entry& e) { return e.id == id; }),
                 entries_.end());
}

void Timers::clear() { entries_.clear(); }

void Timers::tick() {
  const double now = now_seconds();
  std::vector<Callback> due;
  for (auto& e : entries_) {
    if (e.due <= now) {
      due.push_back(e.cb);
      if (e.interval > 0.0) {
        e.due = now + e.interval;
      } else {
        e.interval = -1.0; // mark for removal
      }
    }
  }
  entries_.erase(std::remove_if(entries_.begin(), entries_.end(),
                                [](const Entry& e) { return e.interval < 0.0; }),
                 entries_.end());
  for (auto& cb : due) {
    if (cb) cb();
  }
}

} // namespace iws::core
