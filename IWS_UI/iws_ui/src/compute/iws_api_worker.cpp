// "iws_api" compute worker — runs the IWS HTTP API client inside a compute process.
//
// The UI process (iws_ui_core) sends every API request through this worker via
// ComputeApiTransport, so HTTP, JSON parsing and the session cookie live outside the UI process
// (TECH §6.x "UI process architecture").
//
// Method:
//   iws_api.call { "method": "GET"|"POST"|..., "path": "/api/v1/...", "base": "http://127.0.0.1:8787",
//                  "timeout": <seconds>, "body": <json, optional> }
//     -> the parsed JSON value of a 2xx reply, or an error {code, message, http_status}.
#include <memory>
#include <mutex>
#include <shared_mutex>
#include <string>

#include "iws_ui/api/iws_api.h"
#include "iws_ui/compute/compute_worker.h"
#include "iws_ui/core/job_queue.h"
#include "iws_ui/core/log.h"
#include "iws_ui/net/http_client.h"
#include "iws_ui/net/url.h"

namespace iws::ui::compute::workers::iws_api {

class IwsApiWorker final : public ComputeWorker {
 public:
  IwsApiWorker() : jobs_(1), api_(jobs_, http_, cookies_) {}

  std::string_view id() const override { return "iws_api"; }

  std::vector<std::string> methods() const override { return {"call"}; }

  void on_start(const std::vector<std::string>& args) override {
    for (size_t i = 0; i + 1 < args.size(); ++i) {
      if (args[i] == "--api") {
        std::shared_lock<std::shared_mutex> lock(base_mu_);
        (void)apply_base(args[i + 1]);
      }
    }
  }

  core::Result<core::json::Value> handle(std::string_view method,
                                         const core::json::Value& params) override {
    if (method != "call") {
      return core::Error{"UI_COMPUTE_UNKNOWN_METHOD",
                         "iws_api has no method '" + std::string(method) + "'", 0};
    }
    const core::json::Value* path = params.find("path");
    if (!path || !path->is_string() || path->as_string().empty()) {
      return core::Error{"UI_COMPUTE_BAD_PARAMS", "iws_api.call needs a string 'path'", 0};
    }
    const std::string http_method =
        params.find("method") && params.find("method")->is_string()
            ? params.find("method")->as_string()
            : std::string("GET");
    int timeout = 30;
    if (const core::json::Value* timeout_value = params.find("timeout");
        timeout_value && timeout_value->is_number()) {
      timeout = static_cast<int>(timeout_value->as_int(30));
    }
    const core::json::Value* body = params.find("body");

    if (const core::json::Value* base = params.find("base"); base && base->is_string()) {
      std::unique_lock<std::shared_mutex> lock(base_mu_);
      const auto applied = apply_base_locked(base->as_string());
      if (!applied.ok()) return applied.error();
    }

    std::shared_lock<std::shared_mutex> lock(base_mu_);
    return api_.call(http_method, path->as_string(), body, timeout, nullptr);
  }

 private:
  // Caller holds base_mu_ exclusively.
  core::Result<void> apply_base_locked(const std::string& text) {
    if (has_base_ && base_text_ == text) return core::Result<void>::success();
    auto url = net::parse_url(text);
    if (!url.ok()) {
      return core::Error{"UI_API_BASE_INVALID",
                         "the configured API address is invalid: " + text, 0};
    }
    api_.set_base(url.value());
    base_text_ = text;
    has_base_ = true;
    return core::Result<void>::success();
  }

  core::Result<void> apply_base(const std::string& text) {
    std::unique_lock<std::shared_mutex> lock(base_mu_);
    return apply_base_locked(text);
  }

  std::shared_mutex base_mu_;
  std::string base_text_;
  bool has_base_ = false;

  core::JobQueue jobs_;
  net::HttpClient http_;
  net::CookieJar cookies_;
  api::IwsApi api_;
};

// Factory matched by the generated compute registry (cmake/IwsCompute.cmake).
std::unique_ptr<ComputeWorker> create() { return std::make_unique<IwsApiWorker>(); }

} // namespace iws::ui::compute::workers::iws_api
