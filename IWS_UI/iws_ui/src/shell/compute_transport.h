#pragma once
#include <mutex>
#include <string>

#include "iws_ui/api/iws_api.h"
#include "iws_ui/management/compute_client.h"
#include "iws_ui/net/url.h"

namespace iws::ui::shell {

// Routes IwsApi::call() through the "iws_api" compute worker (TECH §6.x "UI process architecture").
// Worker request: <worker>.call { method, path, base, timeout, body? }.
class ComputeApiTransport final : public api::IwsApiTransport {
 public:
  ComputeApiTransport(management::ComputeClient& client, std::string worker = "iws_api");

  void set_base(const net::Url& base) override;
  core::Result<core::json::Value> call(const std::string& method, const std::string& path,
                                       const core::json::Value* body, int timeout_seconds,
                                       const core::StopToken& token) override;

 private:
  management::ComputeClient& client_;
  std::string worker_;
  mutable std::mutex base_mu_;
  net::Url base_;
  bool has_base_ = false;
};

} // namespace iws::ui::shell
