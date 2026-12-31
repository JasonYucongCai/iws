#pragma once
#include <atomic>
#include <condition_variable>
#include <cstdint>
#include <deque>
#include <functional>
#include <memory>
#include <mutex>
#include <string>
#include <string_view>
#include <thread>
#include <vector>

#include "iws_ui/compute/compute_worker.h"

namespace iws::ui::compute {

// Serves a set of ComputeWorkers over the JSON-lines compute protocol on stdin/stdout.
//
// Built-in methods: `hello` (protocol version, pid, workers + methods), `ping`, `shutdown`.
// Everything else is routed to the worker named by the "<worker>.<method>" prefix. Requests run on
// a small thread pool (default 4) so slow work does not block other workers in the same process.
class WorkerHost {
 public:
  explicit WorkerHost(std::vector<std::unique_ptr<ComputeWorker>> workers, int threads = 4);
  ~WorkerHost();
  WorkerHost(const WorkerHost&) = delete;
  WorkerHost& operator=(const WorkerHost&) = delete;

  // Calls on_start(args) on every worker.
  void start(const std::vector<std::string>& args);

  // Blocking serve loop: reads request lines from stdin until `shutdown`, EOF or request_stop().
  // Writes reply lines to stdout. Returns 0 on clean exit.
  int run();

  // Dispatches one request line synchronously (built-ins + workers, no thread pool). Used by tests
  // and by run() for built-in methods. Returns the reply line without a trailing newline, or an
  // empty string when the line is not a request.
  std::string handle_request(std::string_view line);

  // Asks run() to leave the loop after the current line.
  void request_stop() { stop_requested_.store(true); }

  std::vector<std::string> worker_ids() const;
  std::vector<std::string> methods_for(std::string_view worker) const;

 private:
  core::json::Value hello_result() const;
  core::Result<core::json::Value> dispatch(std::string_view method, const core::json::Value& params);
  void write_line(const std::string& line);
  void worker_pool_loop();

  std::vector<std::unique_ptr<ComputeWorker>> workers_;
  int threads_ = 4;

  // request queue for the thread pool
  std::mutex queue_mu_;
  std::condition_variable queue_cv_;
  std::deque<std::function<void()>> queue_;
  bool pool_stop_ = false;
  std::vector<std::thread> pool_;

  std::mutex write_mu_;
  std::atomic<bool> stop_requested_{false};
  std::atomic<bool> started_{false};
};

} // namespace iws::ui::compute
