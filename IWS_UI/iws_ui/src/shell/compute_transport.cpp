#include "compute_transport.h"

namespace iws::ui::shell {

ComputeApiTransport::ComputeApiTransport(management::ComputeClient& client, std::string worker)
    : client_(client), worker_(std::move(worker)) {}

void ComputeApiTransport::set_base(const net::Url& base) {
  std::lock_guard<std::mutex> lock(base_mu_);
  base_ = base;
  has_base_ = true;
}

core::Result<core::json::Value> ComputeApiTransport::call(const std::string& method,
                                                          const std::string& path,
                                                          const core::json::Value* body,
                                                          int timeout_seconds,
                                                          const core::StopToken& token) {
  management::ComputeCallOptions options;
  options.worker = worker_;
  options.method = worker_ + ".call";
  core::json::Value params = core::json::Value::object();
  params.set("method", method);
  params.set("path", path);
  params.set("timeout", static_cast<std::int64_t>(timeout_seconds));
  {
    std::lock_guard<std::mutex> lock(base_mu_);
    if (has_base_) params.set("base", base_.to_string());
  }
  if (body) params.set("body", *body);
  options.params = std::move(params);
  // Give the compute side the full HTTP timeout plus a margin for the IPC itself.
  options.timeout_ms = timeout_seconds > 0 ? timeout_seconds * 1000 + 5000 : 60000;
  return client_.call(options, token);
}

} // namespace iws::ui::shell
