#pragma once
#include <cstdint>
#include <string>
#include <string_view>

#include "iws_ui/core/job_queue.h"
#include "iws_ui/core/json.h"
#include "iws_ui/core/result.h"

// Client interface for compute workers (TECH §6.2 "UI process architecture"). The UI process talks
// to one or more compute processes through this interface; the concrete implementation is
// ComputePool (compute_pool.h). Calls are blocking and must run on a JobQueue worker thread, never
// on the UI thread.
namespace iws::ui::management {

struct ComputeCallOptions {
  std::string worker;                 // worker id, e.g. "iws_api" or "markdown"
  std::string method;                 // full method name "<worker>.<method>"
  core::json::Value params = core::json::Value::object();
  int timeout_ms = 30000;             // 0 = wait until the reply, process exit or cancellation
};

class ComputeClient {
 public:
  virtual ~ComputeClient() = default;

  // True when at least one compute process is configured.
  virtual bool available() const = 0;

  // True when `worker` is routed to a compute process.
  virtual bool has_worker(std::string_view worker) const = 0;

  // Blocking request/reply. Returns the worker result or a mapped error:
  //   UI_COMPUTE_UNAVAILABLE  no process is configured for the worker
  //   UI_COMPUTE_START        the compute process could not be started
  //   UI_COMPUTE_CLOSED       the process exited before replying
  //   UI_COMPUTE_TIMEOUT      no reply within timeout_ms
  //   UI_REQUEST_CANCELLED    the stop token was set while waiting
  virtual core::Result<core::json::Value> call(const ComputeCallOptions& options,
                                               const core::StopToken& stop = nullptr) = 0;
};

} // namespace iws::ui::management
