#include "iws_ui/api/iws_api.h"

#include "iws_ui/core/log.h"

namespace iws::api {
namespace {

using iws::core::Error;
using iws::core::Result;
using iws::core::json::Value;

Error invalid_response() {
  return Error{"API_RESPONSE_INVALID", "The local service returned an invalid response.", 0};
}

std::string enc(const std::string& id) { return net::percent_encode(id); }

} // namespace

IwsApi::IwsApi(core::JobQueue& jobs, net::HttpClient& http, net::CookieJar& cookies)
    : jobs_(jobs), http_(http), cookies_(cookies) {}

void IwsApi::set_base(const net::Url& base) {
  base_ = base;
  has_base_ = true;
  if (transport_) transport_->set_base(base);
}

void IwsApi::clear_base() { has_base_ = false; }

Result<json::Value> IwsApi::call(const std::string& method, const std::string& path,
                                 const json::Value* body, int timeout_seconds,
                                 const core::StopToken& token) {
  if (!has_base_) {
    return Error{"UI_API_BASE_UNKNOWN", "the local service address is not configured", 0};
  }
  if (transport_) return transport_->call(method, path, body, timeout_seconds, token);
  net::HttpRequest request;
  request.method = method;
  request.path_and_query = path;
  if (body) {
    request.body = body->dump();
    request.has_body = true;
  }
  request.timeout_seconds = timeout_seconds;

  auto response = http_.send(base_, request, cookies_.cookie_header(), token);
  if (!response.ok()) return response.error();
  const auto& resp = response.value();
  if (!resp.set_cookie.empty()) cookies_.set_from_set_cookie(resp.set_cookie);

  if (resp.status >= 200 && resp.status < 300) {
    if (resp.body.empty()) return Value(nullptr);
    auto parsed = core::json::parse(resp.body);
    if (!parsed.ok()) return invalid_response();
    return parsed;
  }

  // Non-2xx: map body.error {code, message}.
  std::string code = "HTTP_ERROR";
  std::string message = "The local service could not complete the request.";
  if (!resp.body.empty()) {
    auto parsed = core::json::parse(resp.body);
    if (parsed.ok() && parsed->is_object()) {
      if (const Value* error = parsed->find("error")) {
        if (error->is_object()) {
          if (const Value* c = error->find("code"); c && c->is_string() && !c->as_string().empty()) {
            code = c->as_string();
          }
          if (const Value* m = error->find("message"); m && m->is_string() && !m->as_string().empty()) {
            message = m->as_string();
          }
        }
      }
    }
  }
  return Error{code, message, resp.status};
}

Result<void> IwsApi::call_void(const std::string& method, const std::string& path,
                               const json::Value* body, int timeout_seconds) {
  if (!has_base_) {
    return Error{"UI_API_BASE_UNKNOWN", "the local service address is not configured", 0};
  }
  if (transport_) {
    auto result = transport_->call(method, path, body, timeout_seconds, nullptr);
    if (!result.ok()) return result.error();
    return Result<void>::success();
  }
  net::HttpRequest request;
  request.method = method;
  request.path_and_query = path;
  if (body) {
    request.body = body->dump();
    request.has_body = true;
  }
  request.timeout_seconds = timeout_seconds;
  auto response = http_.send(base_, request, cookies_.cookie_header());
  if (!response.ok()) return response.error();
  const auto& resp = response.value();
  if (!resp.set_cookie.empty()) cookies_.set_from_set_cookie(resp.set_cookie);
  if (resp.status >= 200 && resp.status < 300) return Result<void>::success();
  std::string code = "HTTP_ERROR";
  std::string message = "The local service could not complete the request.";
  if (!resp.body.empty()) {
    auto parsed = core::json::parse(resp.body);
    if (parsed.ok() && parsed->is_object()) {
      if (const Value* error = parsed->find("error"); error && error->is_object()) {
        if (const Value* c = error->find("code"); c && c->is_string()) code = c->as_string();
        if (const Value* m = error->find("message"); m && m->is_string()) message = m->as_string();
      }
    }
  }
  return Error{code, message, resp.status};
}

Result<std::string> IwsApi::health() {
  auto value = call("GET", "/api/v1/health");
  if (!value.ok()) return value.error();
  if (!value->is_object()) return invalid_response();
  const Value* status = value->find("status");
  if (!status || !status->is_string() ||
      (status->as_string() != "ready" && status->as_string() != "not_ready")) {
    return invalid_response();
  }
  return status->as_string();
}

Result<void> IwsApi::bootstrap(const std::string& token) {
  Value body = Value::object();
  body.set("token", token);
  auto value = call("POST", "/api/v1/auth/bootstrap", &body);
  if (!value.ok()) return value.error();
  if (!value->is_object()) return invalid_response();
  const Value* authenticated = value->find("authenticated");
  if (!authenticated || !authenticated->is_bool()) return invalid_response();
  if (!authenticated->as_bool()) return Error{"UI_AUTH_REQUIRED", "sign-in failed", 401};
  return Result<void>::success();
}

Result<RuntimeInfo> IwsApi::runtime() {
  auto value = call("GET", "/api/v1/runtime");
  if (!value.ok()) return value.error();
  auto parsed = parse_runtime(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<std::vector<SessionSummary>> IwsApi::list_sessions() {
  auto value = call("GET", "/api/v1/sessions?limit=200");
  if (!value.ok()) return value.error();
  auto parsed = parse_session_list(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<SessionSummary> IwsApi::create_session() {
  auto value = call("POST", "/api/v1/sessions");
  if (!value.ok()) return value.error();
  auto parsed = parse_session_summary(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<void> IwsApi::rename_session(const std::string& id, const std::string& name) {
  Value body = Value::object();
  body.set("action", "rename");
  body.set("name", name);
  return call_void("PATCH", "/api/v1/sessions/" + enc(id), &body);
}

Result<void> IwsApi::move_session(const std::string& id, const std::optional<std::string>& project_id) {
  Value body = Value::object();
  body.set("action", "move");
  body.set("project_id", project_id ? Value(*project_id) : Value(nullptr));
  return call_void("PATCH", "/api/v1/sessions/" + enc(id), &body);
}

Result<void> IwsApi::delete_session(const std::string& id) {
  return call_void("DELETE", "/api/v1/sessions/" + enc(id));
}

Result<std::vector<Project>> IwsApi::list_projects() {
  auto value = call("GET", "/api/v1/projects");
  if (!value.ok()) return value.error();
  auto parsed = parse_project_list(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<Project> IwsApi::create_project(const std::string& name) {
  Value body = Value::object();
  body.set("name", name);
  auto value = call("POST", "/api/v1/projects", &body);
  if (!value.ok()) return value.error();
  auto parsed = parse_project(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<void> IwsApi::rename_project(const std::string& id, const std::string& name) {
  Value body = Value::object();
  body.set("name", name);
  return call_void("PATCH", "/api/v1/projects/" + enc(id), &body);
}

Result<void> IwsApi::delete_project(const std::string& id) {
  return call_void("DELETE", "/api/v1/projects/" + enc(id));
}

Result<std::vector<SessionSummary>> IwsApi::project_sessions(const std::string& id) {
  auto value = call("GET", "/api/v1/projects/" + enc(id) + "/sessions?limit=200");
  if (!value.ok()) return value.error();
  auto parsed = parse_session_list(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<std::vector<ChatMessage>> IwsApi::get_messages(const std::string& session_id) {
  auto value = call("GET", "/api/v2/sessions/" + enc(session_id) + "/messages?limit=100");
  if (!value.ok()) return value.error();
  auto parsed = parse_chat_messages(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<TurnEnvelope> IwsApi::send_message(const std::string& session_id,
                                          const SendMessageRequest& request) {
  Value body = Value::object();
  body.set("content", request.content);
  if (request.has_channel_id && !request.channel_id.empty()) body.set("channel_id", request.channel_id);
  if (request.has_model_profile_id && !request.model_profile_id.empty()) {
    body.set("model_profile_id", request.model_profile_id);
  }
  if (request.has_reasoning_effort && !request.reasoning_effort.empty()) {
    body.set("reasoning_effort", request.reasoning_effort);
  }
  if (request.has_permission && !request.permission.empty()) body.set("permission", request.permission);
  if (request.has_turn_id && !request.turn_id.empty()) body.set("turn_id", request.turn_id);
  if (request.has_attachment) {
    Value attachment = Value::object();
    attachment.set("tool", request.attachment_tool);
    if (!request.attachment_input.empty()) attachment.set("input", request.attachment_input);
    body.set("attachment", attachment);
  }
  auto value = call("POST", "/api/v2/sessions/" + enc(session_id) + "/messages", &body, 900);
  if (!value.ok()) return value.error();
  auto parsed = parse_turn_envelope(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<ToolActivity> IwsApi::tool_activity(const std::string& session_id) {
  auto value = call("GET", "/api/v2/sessions/" + enc(session_id) + "/activity");
  if (!value.ok()) return value.error();
  auto parsed = parse_tool_activity(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<void> IwsApi::decide_tool(const std::string& session_id, const std::string& turn_id,
                                 const std::string& approval_id, bool allow) {
  Value body = Value::object();
  body.set("turn_id", turn_id);
  body.set("id", approval_id);
  body.set("allow", allow);
  return call_void("POST", "/api/v2/sessions/" + enc(session_id) + "/activity", &body);
}

Result<void> IwsApi::cancel_turn(const std::string& session_id, const std::string& turn_id) {
  return call_void("POST", "/api/v2/sessions/" + enc(session_id) + "/turns/" + enc(turn_id) + "/cancel");
}

Result<std::vector<TurnDiagnosticsEntry>> IwsApi::turn_diagnostics(const std::string& session_id,
                                                                   int limit) {
  auto value = call("GET", "/api/v2/sessions/" + enc(session_id) + "/diagnostics?limit=" +
                               std::to_string(limit));
  if (!value.ok()) return value.error();
  auto parsed = parse_turn_diagnostics(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<std::vector<Capability>> IwsApi::capabilities() {
  auto value = call("GET", "/api/v1/capabilities");
  if (!value.ok()) return value.error();
  auto parsed = parse_capabilities(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<std::vector<Capability>> IwsApi::set_capability(const std::string& id, bool enabled) {
  Value body = Value::object();
  body.set("enabled", enabled);
  auto value = call("PATCH", "/api/v1/capabilities/" + enc(id), &body);
  if (!value.ok()) return value.error();
  auto parsed = parse_capabilities(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<CapabilityRunResult> IwsApi::run_capability(const std::string& id, const std::string& input) {
  Value body = Value::object();
  body.set("input", input);
  auto value = call("POST", "/api/v1/capabilities/" + enc(id) + "/run", &body, 900);
  if (!value.ok()) return value.error();
  auto parsed = parse_capability_run(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<std::vector<ArsenalInventoryItem>> IwsApi::arsenal_inventory() {
  auto value = call("GET", "/api/v1/arsenal/inventory");
  if (!value.ok()) return value.error();
  auto parsed = parse_arsenal_inventory(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<Guardrails> IwsApi::guardrails() {
  auto value = call("GET", "/api/v1/settings/guardrails");
  if (!value.ok()) return value.error();
  auto parsed = parse_guardrails(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<Guardrails> IwsApi::save_guardrails(const Guardrails& g) {
  Value body = Value::object();
  body.set("max_tool_calls", g.max_tool_calls);
  body.set("max_rounds", g.max_rounds);
  auto value = call("PATCH", "/api/v1/settings/guardrails", &body);
  if (!value.ok()) return value.error();
  auto parsed = parse_guardrails(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<std::vector<ManagedBackend>> IwsApi::backends() {
  auto value = call("GET", "/api/v1/settings/backends");
  if (!value.ok()) return value.error();
  auto parsed = parse_backends(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<std::string> IwsApi::save_backend(const SaveBackendRequest& request) {
  Value body = Value::object();
  if (!request.name.empty()) body.set("name", request.name);
  body.set("backend", backend_spec_to_json(request.backend));
  if (request.has_api_key) body.set("api_key", request.api_key);
  if (request.clear_api_key) body.set("clear_api_key", true);
  const std::string path = request.id.empty() ? "/api/v1/settings/backends"
                                              : "/api/v1/settings/backends/" + enc(request.id);
  auto value = call(request.id.empty() ? "POST" : "PATCH", path, &body);
  if (!value.ok()) return value.error();
  if (!value->is_object()) return invalid_response();
  const Value* id = value->find("id");
  if (!id || !id->is_string()) return invalid_response();
  return id->as_string();
}

Result<void> IwsApi::delete_backend(const std::string& id) {
  return call_void("DELETE", "/api/v1/settings/backends/" + enc(id));
}

Result<std::vector<Automation>> IwsApi::automations() {
  auto value = call("GET", "/api/v1/automations");
  if (!value.ok()) return value.error();
  auto parsed = parse_automations(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<std::vector<std::string>> IwsApi::automation_folders() {
  auto value = call("GET", "/api/v1/automation-folders");
  if (!value.ok()) return value.error();
  auto parsed = parse_string_list(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<Automation> IwsApi::save_automation(const AutomationInput& input, const std::string& existing_id) {
  Value body = automation_input_to_json(input);
  const std::string path =
      existing_id.empty() ? "/api/v1/automations" : "/api/v1/automations/" + enc(existing_id);
  auto value = call(existing_id.empty() ? "POST" : "PATCH", path, &body);
  if (!value.ok()) return value.error();
  auto parsed = parse_automation(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

Result<void> IwsApi::delete_automation(const std::string& id) {
  return call_void("DELETE", "/api/v1/automations/" + enc(id));
}

Result<TurnEnvelope> IwsApi::run_automation(const std::string& id, const std::string& session_id,
                                            const std::string& turn_id) {
  Value body = Value::object();
  body.set("session_id", session_id);
  body.set("turn_id", turn_id);
  auto value = call("POST", "/api/v1/automations/" + enc(id) + "/run", &body, 900);
  if (!value.ok()) return value.error();
  auto parsed = parse_turn_envelope(*value);
  if (!parsed.ok()) return parsed.error();
  return parsed;
}

} // namespace iws::api
