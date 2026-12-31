#pragma once
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <vector>

#include "iws_ui/core/json.h"
#include "iws_ui/core/result.h"

// Compute workers: the units of computation that run inside a compute process (iws_ui_compute).
// A worker is identified by an id ("markdown", "iws_api", ...) and handles methods addressed as
// "<worker>.<method>" on the compute protocol (../ui_management/include/iws_ui/management/compute_protocol.h).
namespace iws::ui::compute {

class ComputeWorker {
 public:
  virtual ~ComputeWorker() = default;

  // Stable identifier, also the method prefix: "iws_api" -> methods "iws_api.call", ...
  virtual std::string_view id() const = 0;

  // Methods exposed by this worker (names without the prefix), for `hello` and `--list`.
  virtual std::vector<std::string> methods() const = 0;

  // Called once before the first request with the arguments after `--` on the compute host command
  // line (e.g. {"--api", "http://127.0.0.1:8787"}).
  virtual void on_start(const std::vector<std::string>& args) { (void)args; }

  // Handles one request. `method` is the name after the worker prefix (for "iws_api.call" it is
  // "call"); `params` is always an object (possibly empty). Runs on a host thread; concurrent calls
  // are possible so implementations must be thread-safe (or protect their state internally).
  virtual core::Result<core::json::Value> handle(std::string_view method,
                                                 const core::json::Value& params) = 0;

  // Called once after the serve loop ends.
  virtual void on_stop() {}
};

using WorkerFactory = std::unique_ptr<ComputeWorker> (*)();

// One entry of the generated registry (see compute_registry.h and cmake/IwsCompute.cmake).
struct WorkerRegistration {
  std::string_view id;
  WorkerFactory factory;
};

} // namespace iws::ui::compute
