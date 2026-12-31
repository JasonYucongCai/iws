#pragma once
#include <cstdint>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include "iws_ui/api/api_types.h"
#include "iws_ui/core/job_queue.h"
#include "iws_ui/net/http_client.h"
#include "iws_ui/net/url.h"

// IWS API client (INV 3, TECH 8.4). All functions are synchronous and must be called from worker
// threads (through core::JobQueue) or from tests; the UI thread uses the async wrappers of the shell.
namespace iws::api {

struct SendMessageRequest {
  std::string content;
  std::string channel_id;
  std::string model_profile_id;
  std::string reasoning_effort;
  std::string permission;
  std::string turn_id;
  std::string attachment_tool;
  std::string attachment_input;
  bool has_channel_id = false;
  bool has_model_profile_id = false;
  bool has_reasoning_effort = false;
  bool has_permission = false;
  bool has_turn_id = false;
  bool has_attachment = false;
};

struct SaveBackendRequest {
  std::string id; // empty for POST (new)
  std::string name;
  BackendSpec backend;
  std::string api_key;
  bool has_api_key = false;
  bool clear_api_key = false;
};

// Optional transport hook. When attached, IwsApi::call()/call_void() forward the HTTP exchange to
// it instead of the in-process HttpClient. This is how the UI process routes the IWS API through a
// compute process (TECH §6.2 "UI process architecture"). The contract is the same: parsed JSON on
// a 2xx reply, Error{code, message, http_status} otherwise.
class IwsApiTransport {
 public:
  virtual ~IwsApiTransport() = default;
  virtual void set_base(const net::Url& base) = 0;
  virtual core::Result<json::Value> call(const std::string& method, const std::string& path,
                                         const json::Value* body, int timeout_seconds,
                                         const core::StopToken& token) = 0;
};

class IwsApi {
 public:
  IwsApi(core::JobQueue& jobs, net::HttpClient& http, net::CookieJar& cookies);

  // nullptr = in-process HTTP (default). Not owned.
  void set_transport(IwsApiTransport* transport) { transport_ = transport; }
  IwsApiTransport* transport() const { return transport_; }

  void set_base(const net::Url& base);
  void clear_base();
  const net::Url& base() const { return base_; }
  bool has_base() const { return has_base_; }

  // ---- transport -------------------------------------------------------
  Result<json::Value> call(const std::string& method, const std::string& path,
                           const json::Value* body = nullptr, int timeout_seconds = 30,
                           const core::StopToken& token = nullptr);
  Result<void> call_void(const std::string& method, const std::string& path,
                         const json::Value* body = nullptr, int timeout_seconds = 30);

  // ---- typed endpoints -------------------------------------------------
  Result<std::string> health();
  Result<void> bootstrap(const std::string& token);
  Result<RuntimeInfo> runtime();
  Result<std::vector<SessionSummary>> list_sessions();
  Result<SessionSummary> create_session();
  Result<void> rename_session(const std::string& id, const std::string& name);
  Result<void> move_session(const std::string& id, const std::optional<std::string>& project_id);
  Result<void> delete_session(const std::string& id);
  Result<std::vector<Project>> list_projects();
  Result<Project> create_project(const std::string& name);
  Result<void> rename_project(const std::string& id, const std::string& name);
  Result<void> delete_project(const std::string& id);
  Result<std::vector<SessionSummary>> project_sessions(const std::string& id);
  Result<std::vector<ChatMessage>> get_messages(const std::string& session_id);
  Result<TurnEnvelope> send_message(const std::string& session_id, const SendMessageRequest& request);
  Result<ToolActivity> tool_activity(const std::string& session_id);
  Result<void> decide_tool(const std::string& session_id, const std::string& turn_id,
                           const std::string& approval_id, bool allow);
  Result<void> cancel_turn(const std::string& session_id, const std::string& turn_id);
  Result<std::vector<TurnDiagnosticsEntry>> turn_diagnostics(const std::string& session_id,
                                                             int limit = 100);
  Result<std::vector<Capability>> capabilities();
  Result<std::vector<Capability>> set_capability(const std::string& id, bool enabled);
  Result<CapabilityRunResult> run_capability(const std::string& id, const std::string& input);
  Result<std::vector<ArsenalInventoryItem>> arsenal_inventory();
  Result<Guardrails> guardrails();
  Result<Guardrails> save_guardrails(const Guardrails& g);
  Result<std::vector<ManagedBackend>> backends();
  Result<std::string> save_backend(const SaveBackendRequest& request);
  Result<void> delete_backend(const std::string& id);
  Result<std::vector<Automation>> automations();
  Result<std::vector<std::string>> automation_folders();
  Result<Automation> save_automation(const AutomationInput& input, const std::string& existing_id = "");
  Result<void> delete_automation(const std::string& id);
  Result<TurnEnvelope> run_automation(const std::string& id, const std::string& session_id,
                                      const std::string& turn_id);

 private:
  core::JobQueue& jobs_;
  net::HttpClient& http_;
  net::CookieJar& cookies_;
  net::Url base_;
  bool has_base_ = false;
  IwsApiTransport* transport_ = nullptr;
};

} // namespace iws::api
