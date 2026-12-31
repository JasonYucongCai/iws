#pragma once
#include <atomic>
#include <condition_variable>
#include <cstdint>
#include <deque>
#include <functional>
#include <memory>
#include <mutex>
#include <thread>
#include <vector>

#include "iws_ui/core/result.h"

namespace iws::core {

// In-house StopToken (TECH 6.3): shared atomic flag, avoids std::jthread/std::stop_token.
struct StopFlag {
  std::atomic<bool> stop{false};
};
using StopToken = std::shared_ptr<StopFlag>;

template <class T>
class JobHandle {
 public:
  JobHandle() = default;
  explicit JobHandle(StopToken token) : token_(std::move(token)) {}
  void cancel() const {
    if (token_) token_->stop.store(true);
  }
  bool valid() const noexcept { return static_cast<bool>(token_); }
  bool cancelled() const noexcept { return token_ && token_->stop.load(); }

 private:
  StopToken token_;
};

class Generation {
 public:
  uint64_t next() noexcept { return ++value_; }
  uint64_t current() const noexcept { return value_; }

 private:
  uint64_t value_ = 0;
};

// Worker pool; completion callbacks run on the UI thread in drain_completions().
class JobQueue {
 public:
  explicit JobQueue(std::size_t workers = 0);
  ~JobQueue();
  JobQueue(const JobQueue&) = delete;
  JobQueue& operator=(const JobQueue&) = delete;

  template <class T>
  JobHandle<T> submit(std::function<Result<T>(const StopToken&)> work,
                      std::function<void(Result<T>)> on_done) {
    auto token = std::make_shared<StopFlag>();
    auto done = std::make_shared<std::function<void(Result<T>)>>(std::move(on_done));
    enqueue([this, work = std::move(work), done, token]() {
      Result<T> result = [&]() -> Result<T> {
        try {
          return work(token);
        } catch (const std::exception& e) {
          return Result<T>(Error{"UI_JOB_EXCEPTION", e.what(), 0});
        } catch (...) {
          return Result<T>(Error{"UI_JOB_EXCEPTION", "worker job threw an exception", 0});
        }
      }();
      auto completion = [done, result = std::move(result)]() mutable { (*done)(std::move(result)); };
      {
        std::lock_guard<std::mutex> lock(completion_mu_);
        completions_.push_back(std::move(completion));
      }
    });
    return JobHandle<T>(token);
  }

  JobHandle<void> submit_void(std::function<Error(const StopToken&)> work,
                              std::function<void(const Error&)> on_done);

  void drain_completions(); // UI thread only
  bool has_pending() const;
  void shutdown();
  std::size_t worker_count() const { return workers_.size(); }

 private:
  using Task = std::function<void()>;
  void enqueue(Task task);

  std::vector<std::thread> workers_;
  std::deque<Task> queue_;
  mutable std::mutex queue_mu_;
  std::condition_variable cv_;
  bool stopping_ = false;

  mutable std::mutex completion_mu_;
  std::vector<std::function<void()>> completions_;
};

// UI-thread timers for polling schedules (TECH 8.6).
class Timers {
 public:
  using Callback = std::function<void()>;

  uint32_t every(double seconds, Callback cb);
  uint32_t after(double seconds, Callback cb);
  void cancel(uint32_t id);
  void clear();
  void tick(); // UI thread
  bool empty() const { return entries_.empty(); }

 private:
  struct Entry {
    uint32_t id = 0;
    double due = 0.0;
    double interval = 0.0; // 0 = one-shot
    Callback cb;
  };
  static double now_seconds();
  std::vector<Entry> entries_;
  uint32_t next_id_ = 1;
};

} // namespace iws::core
