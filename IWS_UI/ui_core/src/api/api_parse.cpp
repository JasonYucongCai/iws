#include "iws_ui/api/api_types.h"

#include <algorithm>

namespace iws::api {
namespace {

using iws::core::Error;
using iws::core::Result;
using iws::core::json::Value;

Error invalid_response() {
  return Error{"API_RESPONSE_INVALID", "The local service returned an invalid response.", 0};
}

struct Obj {
  const Value* v = nullptr;
  bool ok = true;

  explicit Obj(const Value& value) : v(&value), ok(value.is_object()) {}

  std::string req_string(const char* key) {
    if (!ok) return {};
    const Value* m = v->find(key);
    if (!m || !m->is_string()) {
      ok = false;
      return {};
    }
    return m->as_string();
  }
  std::string opt_string(const char* key, const std::string& fallback = "") {
    if (!ok) return fallback;
    const Value* m = v->find(key);
    if (!m || !m->is_string()) return fallback;
    return m->as_string();
  }
  int64_t req_int(const char* key) {
    if (!ok) return 0;
    const Value* m = v->find(key);
    if (!m || !m->is_int()) {
      ok = false;
      return 0;
    }
    return m->as_int();
  }
  int64_t opt_int(const char* key, int64_t fallback = 0) {
    if (!ok) return fallback;
    const Value* m = v->find(key);
    if (!m || !m->is_number()) return fallback;
    return m->as_int();
  }
  bool req_bool(const char* key) {
    if (!ok) return false;
    const Value* m = v->find(key);
    if (!m || !m->is_bool()) {
      ok = false;
      return false;
    }
    return m->as_bool();
  }
  bool opt_bool(const char* key, bool fallback = false) {
    if (!ok) return fallback;
    const Value* m = v->find(key);
    if (!m || !m->is_bool()) return fallback;
    return m->as_bool();
  }
};

std::vector<std::string> read_string_array(const Value& v) {
  std::vector<std::string> out;
  if (!v.is_array()) return out;
  for (const auto& item : v.items()) {
    if (item.is_string()) out.push_back(item.as_string());
  }
  return out;
}

Result<Incidence> parse_incidence(const Value& value) {
  Obj inc(value);
  Incidence out;
  out.present = true;
  out.ipp_incidence = inc.opt_bool("IPP_incidence", false);
  out.truncated = inc.opt_bool("truncated", false);
  if (const Value* events = value.find("events")) {
    if (events->is_array()) {
      for (const auto& ev : events->items()) {
        Obj e(ev);
        IncidenceEvent item;
        item.node = e.opt_string("node");
        item.channel = e.opt_string("channel");
        item.stage = e.opt_string("stage");
        item.from_channel = e.opt_string("from_channel");
        item.edge = e.opt_string("edge");
        if (!e.ok) return invalid_response();
        out.events.push_back(std::move(item));
      }
    }
  }
  if (const Value* graph = value.find("graph")) {
    if (graph->is_object()) {
      Obj g(*graph);
      out.graph.present = true;
      out.graph.node = g.opt_string("node");
      out.graph.truncated = g.opt_bool("truncated", false);
      if (const Value* ch = graph->find("channels")) out.graph.channels = read_string_array(*ch);
      if (const Value* routes = graph->find("routes")) {
        if (routes->is_array()) {
          for (const auto& r : routes->items()) {
            Obj ro(r);
            IncidenceRoute route;
            route.from = ro.opt_string("from");
            route.to = ro.opt_string("to");
            route.edge = ro.opt_string("edge");
            route.mode = ro.opt_string("mode");
            if (!ro.ok) return invalid_response();
            out.graph.routes.push_back(std::move(route));
          }
        }
      }
      if (!g.ok) return invalid_response();
    } else if (!graph->is_null()) {
      return invalid_response();
    }
  }
  if (!inc.ok) return invalid_response();
  return out;
}

Result<TurnTrace> parse_turn_trace(const Value& value) {
  Obj t(value);
  TurnTrace out;
  out.turn_id = t.opt_string("turn_id");
  out.model_round = t.opt_int("model_round", 0);
  out.max_rounds = t.opt_int("max_rounds", 0);
  out.tool_calls = t.opt_int("tool_calls", 0);
  out.max_tool_calls = t.opt_int("max_tool_calls", 0);
  if (const Value* incidence = value.find("incidence")) {
    if (incidence->is_object()) {
      auto parsed = parse_incidence(*incidence);
      if (!parsed.ok()) return parsed.error();
      out.incidence = std::move(parsed.value());
    }
  }
  if (const Value* notes = value.find("notes")) {
    if (notes->is_array()) {
      for (const auto& n : notes->items()) {
        Obj no(n);
        TraceNote note;
        note.round = no.opt_int("round", 0);
        note.text = no.opt_string("text");
        if (!no.ok) return invalid_response();
        out.notes.push_back(std::move(note));
      }
    }
  }
  if (const Value* events = value.find("events")) {
    if (events->is_array()) {
      for (const auto& e : events->items()) {
        Obj eo(e);
        TraceEvent item;
        item.id = eo.opt_string("id");
        item.tool = eo.req_string("tool");
        item.input = eo.opt_string("input");
        item.status = eo.req_string("status");
        item.result = eo.opt_string("result");
        if (!eo.ok) return invalid_response();
        out.events.push_back(std::move(item));
      }
    }
  }
  if (!t.ok) return invalid_response();
  return out;
}

Result<BackendSpec> parse_backend_spec(const Value& value) {
  Obj o(value);
  BackendSpec spec;
  spec.provider = o.req_string("provider");
  spec.model = o.req_string("model");
  spec.model_name = o.req_string("model_name");
  spec.api_type = o.req_string("api_type");
  spec.tool_calling = o.req_bool("tool_calling");
  spec.vision = o.req_bool("vision");
  spec.thinking = o.req_bool("thinking");
  spec.max_input_tokens = o.req_int("max_input_tokens");
  spec.max_output_tokens = o.req_int("max_output_tokens");
  auto nullable_string = [&](const char* key, std::optional<std::string>& out) {
    const Value* m = value.find(key);
    if (!m || m->is_null()) return;
    if (!m->is_string()) {
      o.ok = false;
      return;
    }
    out = m->as_string();
  };
  nullable_string("endpoint", spec.endpoint);
  nullable_string("reasoning_effort_format", spec.reasoning_effort_format);
  nullable_string("default_reasoning_effort", spec.default_reasoning_effort);
  auto nullable_number = [&](const char* key, std::optional<double>& out) {
    const Value* m = value.find(key);
    if (!m || m->is_null()) return;
    if (!m->is_number()) {
      o.ok = false;
      return;
    }
    out = m->as_double();
  };
  nullable_number("input_cost_per_1k", spec.input_cost_per_1k);
  nullable_number("output_cost_per_1k", spec.output_cost_per_1k);
  if (const Value* efforts = value.find("supports_reasoning_effort")) {
    spec.supports_reasoning_effort = read_string_array(*efforts);
  }
  if (!o.ok) return invalid_response();
  return spec;
}

Result<AutomationInput> parse_automation_input_fields(const Value& value, AutomationInput& input) {
  Obj o(value);
  input.name = o.req_string("name");
  input.prompt = o.req_string("prompt");
  input.enabled = o.req_bool("enabled");
  input.trigger = o.req_string("trigger");
  input.mode = o.req_string("mode");
  input.permission_mode = o.req_string("permission_mode");
  if (const Value* channel = value.find("channel_id")) {
    if (channel->is_string()) {
      input.channel_id = channel->as_string();
      input.has_channel_id = true;
    }
  }
  if (const Value* model = value.find("model_profile_id")) {
    if (model->is_string()) {
      input.model_profile_id = model->as_string();
      input.has_model_profile_id = true;
    }
  }
  if (const Value* time = value.find("schedule_time")) {
    if (time->is_string()) {
      input.schedule_time = time->as_string();
      input.has_schedule_time = true;
    }
  }
  if (const Value* folder = value.find("folder_path")) {
    if (folder->is_string()) {
      input.folder_path = folder->as_string();
      input.has_folder_path = true;
    }
  }
  if (!o.ok) return invalid_response();
  return Result<AutomationInput>(input);
}

} // namespace

bool valid_reason_code(std::string_view code) {
  if (code.empty() || code.size() > 64) return false;
  for (const char c : code) {
    if (!((c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_')) return false;
  }
  return true;
}

bool valid_profile_file(std::string_view file) {
  if (file.empty() || file.size() > 64) return false;
  for (const char c : file) {
    if (!((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '.' ||
          c == '_' || c == '-')) {
      return false;
    }
  }
  return true;
}

Result<RuntimeInfo> parse_runtime(const Value& v) {
  Obj o(v);
  RuntimeInfo info;
  if (const Value* channels = v.find("channels")) {
    info.channels = read_string_array(*channels);
  } else {
    o.ok = false;
  }
  info.default_channel = o.req_string("default_channel");
  info.provider = o.req_string("provider");
  info.model = o.req_string("model");
  info.default_model_profile_id = o.opt_string("default_model_profile_id");
  if (const Value* profiles = v.find("model_profiles")) {
    if (profiles->is_array()) {
      for (const auto& p : profiles->items()) {
        Obj po(p);
        ModelProfile profile;
        profile.id = po.req_string("id");
        profile.name = po.opt_string("name");
        profile.provider = po.req_string("provider");
        profile.model = po.req_string("model");
        profile.model_name = po.opt_string("model_name");
        profile.api_type = po.opt_string("api_type");
        profile.default_reasoning_effort = po.opt_string("default_reasoning_effort");
        if (const Value* efforts = p.find("supports_reasoning_effort")) {
          profile.supports_reasoning_effort = read_string_array(*efforts);
        }
        if (!po.ok) return invalid_response();
        info.model_profiles.push_back(std::move(profile));
      }
    }
  }
  if (const Value* unavailable = v.find("unavailable_model_profiles")) {
    if (unavailable->is_array()) {
      if (unavailable->size() > 64) return invalid_response();
      for (const auto& u : unavailable->items()) {
        Obj uo(u);
        UnavailableProfile item;
        item.profile_file = uo.req_string("profile_file");
        item.reason_code = uo.req_string("reason_code");
        if (!uo.ok || !valid_profile_file(item.profile_file) || !valid_reason_code(item.reason_code)) {
          return invalid_response();
        }
        info.unavailable_model_profiles.push_back(std::move(item));
      }
    }
  }
  if (!o.ok) return invalid_response();
  return info;
}

Result<SessionSummary> parse_session_summary(const Value& v) {
  Obj o(v);
  SessionSummary s;
  s.session_id = o.req_string("session_id");
  s.title = o.req_string("title");
  s.created_at_unix_ms = o.req_int("created_at_unix_ms");
  s.updated_at_unix_ms = o.req_int("updated_at_unix_ms");
  if (!o.ok) return invalid_response();
  return s;
}

Result<std::vector<SessionSummary>> parse_session_list(const Value& v) {
  if (!v.is_array()) return invalid_response();
  std::vector<SessionSummary> out;
  out.reserve(v.size());
  for (const auto& item : v.items()) {
    auto parsed = parse_session_summary(item);
    if (!parsed.ok()) return invalid_response();
    out.push_back(std::move(parsed.value()));
  }
  return out;
}

Result<Project> parse_project(const Value& v) {
  Obj o(v);
  Project p;
  p.project_id = o.req_string("project_id");
  p.name = o.req_string("name");
  if (!o.ok) return invalid_response();
  return p;
}

Result<std::vector<Project>> parse_project_list(const Value& v) {
  if (!v.is_array()) return invalid_response();
  std::vector<Project> out;
  for (const auto& item : v.items()) {
    auto parsed = parse_project(item);
    if (!parsed.ok()) return invalid_response();
    out.push_back(std::move(parsed.value()));
  }
  return out;
}

Result<ChatMessage> parse_chat_message(const Value& v) {
  Obj o(v);
  ChatMessage m;
  m.message_id = o.req_string("message_id");
  m.session_id = o.req_string("session_id");
  m.role = o.req_string("role");
  m.content = o.req_string("content");
  m.created_at_unix_ms = o.req_int("created_at_unix_ms");
  if (m.role != "user" && m.role != "assistant") return invalid_response();
  if (const Value* outcome = v.find("outcome")) {
    if (outcome->is_object()) {
      Obj oo(*outcome);
      Outcome out;
      out.version = static_cast<int>(oo.req_int("version"));
      out.status = oo.req_string("status");
      out.reason_code = oo.opt_string("reason_code");
      if (!oo.ok || out.version != 1) return invalid_response();
      if (out.status == "completed") {
        if (!out.reason_code.empty()) return invalid_response();
      } else if (out.reason_code.empty() || !valid_reason_code(out.reason_code)) {
        return invalid_response();
      }
      m.outcome = std::move(out);
    } else if (!outcome->is_null()) {
      return invalid_response();
    }
  }
  if (!o.ok) return invalid_response();
  return m;
}

Result<std::vector<ChatMessage>> parse_chat_messages(const Value& v) {
  if (!v.is_array()) return invalid_response();
  std::vector<ChatMessage> out;
  for (const auto& item : v.items()) {
    auto parsed = parse_chat_message(item);
    if (!parsed.ok()) return invalid_response();
    out.push_back(std::move(parsed.value()));
  }
  return out;
}

Result<TurnEnvelope> parse_turn_envelope(const Value& v) {
  Obj o(v);
  TurnEnvelope env;
  env.version = static_cast<int>(o.req_int("version"));
  if (!o.ok || env.version != 1) return invalid_response();
  const Value* outcome = v.find("outcome");
  if (!outcome || !outcome->is_object()) return invalid_response();
  {
    Obj oo(*outcome);
    env.outcome.version = static_cast<int>(oo.req_int("version"));
    env.outcome.status = oo.req_string("status");
    env.outcome.reason_code = oo.opt_string("reason_code");
    if (!oo.ok || env.outcome.version != 1) return invalid_response();
  }
  const Value* message = v.find("message");
  if (!message || !message->is_object()) return invalid_response();
  {
    auto parsed = parse_chat_message(*message);
    if (!parsed.ok()) return invalid_response();
    env.message = std::move(parsed.value());
  }
  if (message->find("outcome") && !message->find("outcome")->is_null()) return invalid_response();

  const bool needs_error = env.outcome.status == "cancelled" || env.outcome.status == "budget_exhausted" ||
                           env.outcome.status == "failed";
  if (const Value* err = v.find("error")) {
    if (!err->is_null()) {
      if (!needs_error) return invalid_response();
      Obj eo(*err);
      TurnError te;
      te.code = eo.req_string("code");
      te.message = eo.req_string("message");
      if (!eo.ok) return invalid_response();
      env.error = std::move(te);
    }
  }
  if (needs_error) {
    if (!env.error) return invalid_response();
    if (env.error->code != env.outcome.reason_code) return invalid_response();
    if (env.error->message.empty() || env.error->message != env.message.content) return invalid_response();
  }
  if (env.outcome.status == "completed") {
    if (!env.outcome.reason_code.empty()) return invalid_response();
  } else if (env.outcome.reason_code.empty() || !valid_reason_code(env.outcome.reason_code)) {
    return invalid_response();
  }
  return env;
}

Result<ToolActivity> parse_tool_activity(const Value& v) {
  Obj o(v);
  ToolActivity activity;
  auto trace = parse_turn_trace(v);
  if (!trace.ok()) return invalid_response();
  static_cast<TurnTrace&>(activity) = std::move(trace.value());
  activity.active = o.opt_bool("active", false);
  if (const Value* approval = v.find("approval")) {
    if (approval->is_object()) {
      Obj ao(*approval);
      Approval a;
      a.id = ao.req_string("id");
      a.tool = ao.req_string("tool");
      a.authority = ao.req_string("authority");
      if (const Value* input = approval->find("input")) {
        if (input->is_string()) {
          a.input = input->as_string();
          a.has_input = true;
        }
      }
      if (const Value* args = approval->find("arguments")) {
        if (!args->is_null()) {
          a.arguments = *args;
          a.has_arguments = true;
        }
      }
      if (!ao.ok) return invalid_response();
      activity.approval = std::move(a);
    } else if (!approval->is_null()) {
      return invalid_response();
    }
  }
  if (!o.ok) return invalid_response();
  return activity;
}

Result<std::vector<TurnDiagnosticsEntry>> parse_turn_diagnostics(const Value& v) {
  if (!v.is_array()) return invalid_response();
  std::vector<TurnDiagnosticsEntry> out;
  for (const auto& item : v.items()) {
    Obj o(item);
    TurnDiagnosticsEntry entry;
    entry.message_id = o.req_string("message_id");
    const Value* diag = item.find("diagnostics");
    if (!diag || !diag->is_object()) return invalid_response();
    auto trace = parse_turn_trace(*diag);
    if (!trace.ok()) return invalid_response();
    entry.diagnostics = std::move(trace.value());
    if (!o.ok) return invalid_response();
    out.push_back(std::move(entry));
  }
  return out;
}

Result<std::vector<Capability>> parse_capabilities(const Value& v) {
  if (!v.is_array()) return invalid_response();
  std::vector<Capability> out;
  for (const auto& item : v.items()) {
    Obj o(item);
    Capability c;
    c.id = o.req_string("id");
    c.enabled = o.req_bool("enabled");
    c.available = o.req_bool("available");
    if (!o.ok) return invalid_response();
    out.push_back(std::move(c));
  }
  return out;
}

Result<std::vector<ArsenalInventoryItem>> parse_arsenal_inventory(const Value& v) {
  if (!v.is_array()) return invalid_response();
  std::vector<ArsenalInventoryItem> out;
  for (const auto& item : v.items()) {
    Obj o(item);
    ArsenalInventoryItem record;
    record.folder = o.req_string("folder");
    record.capability = o.opt_string("capability");
    record.declares_node = o.opt_bool("declares_node", false);
    record.available = o.opt_bool("available", false);
    record.enabled = o.opt_bool("enabled", false);
    if (!o.ok) return invalid_response();
    out.push_back(std::move(record));
  }
  return out;
}

Result<CapabilityRunResult> parse_capability_run(const Value& v) {
  Obj o(v);
  CapabilityRunResult result;
  result.text = o.opt_string("text");
  result.markdown = o.opt_string("markdown");
  result.error = o.opt_string("error");
  result.has_error = !result.error.empty();
  result.review_required = o.opt_bool("review_required", false);
  if (!o.ok) return invalid_response();
  return result;
}

Result<Guardrails> parse_guardrails(const Value& v) {
  Obj o(v);
  Guardrails g;
  g.max_tool_calls = o.req_int("max_tool_calls");
  g.max_rounds = o.req_int("max_rounds");
  if (!o.ok) return invalid_response();
  return g;
}

Result<std::vector<ManagedBackend>> parse_backends(const Value& v) {
  if (!v.is_array()) return invalid_response();
  std::vector<ManagedBackend> out;
  for (const auto& item : v.items()) {
    Obj o(item);
    ManagedBackend backend;
    backend.id = o.req_string("id");
    backend.name = o.opt_string("name");
    backend.key_configured = o.opt_bool("key_configured", false);
    const Value* spec = item.find("backend");
    if (!spec) return invalid_response();
    auto parsed = parse_backend_spec(*spec);
    if (!parsed.ok()) return invalid_response();
    backend.backend = std::move(parsed.value());
    if (!o.ok) return invalid_response();
    out.push_back(std::move(backend));
  }
  return out;
}

Result<Automation> parse_automation(const Value& v) {
  Automation out;
  auto input = parse_automation_input_fields(v, out);
  if (!input.ok()) return input.error();
  Obj o(v);
  out.id = o.req_string("id");
  out.project_id = o.opt_string("project_id");
  out.last_scheduled_date = o.opt_string("last_scheduled_date");
  if (const Value* history = v.find("run_history")) {
    if (history->is_array()) {
      for (const auto& r : history->items()) {
        Obj ro(r);
        AutomationRun run;
        run.id = ro.req_string("id");
        run.status = ro.req_string("status");
        run.session_id = ro.opt_string("session_id");
        run.summary = ro.opt_string("summary");
        run.started_at_unix_ms = ro.req_int("started_at_unix_ms");
        if (const Value* finished = r.find("finished_at_unix_ms")) {
          if (finished->is_int()) run.finished_at_unix_ms = finished->as_int();
        }
        if (!ro.ok) return invalid_response();
        out.run_history.push_back(std::move(run));
      }
    }
  }
  if (!o.ok) return invalid_response();
  return out;
}

Result<std::vector<Automation>> parse_automations(const Value& v) {
  if (!v.is_array()) return invalid_response();
  std::vector<Automation> out;
  for (const auto& item : v.items()) {
    auto parsed = parse_automation(item);
    if (!parsed.ok()) return invalid_response();
    out.push_back(std::move(parsed.value()));
  }
  return out;
}

Result<std::vector<std::string>> parse_string_list(const Value& v) {
  if (!v.is_array()) return invalid_response();
  std::vector<std::string> out;
  for (const auto& item : v.items()) {
    if (!item.is_string()) return invalid_response();
    out.push_back(item.as_string());
  }
  return out;
}

json::Value automation_input_to_json(const AutomationInput& input) {
  Value out = Value::object();
  out.set("name", input.name);
  out.set("prompt", input.prompt);
  out.set("enabled", input.enabled);
  out.set("trigger", input.trigger);
  out.set("mode", input.mode);
  out.set("permission_mode", input.permission_mode);
  if (input.has_channel_id && !input.channel_id.empty()) out.set("channel_id", input.channel_id);
  if (input.has_model_profile_id && !input.model_profile_id.empty()) {
    out.set("model_profile_id", input.model_profile_id);
  }
  if (input.has_schedule_time && !input.schedule_time.empty()) out.set("schedule_time", input.schedule_time);
  if (input.has_folder_path && !input.folder_path.empty()) out.set("folder_path", input.folder_path);
  return out;
}

json::Value backend_spec_to_json(const BackendSpec& spec) {
  Value out = Value::object();
  out.set("provider", spec.provider);
  out.set("model", spec.model);
  out.set("model_name", spec.model_name);
  out.set("api_type", spec.api_type);
  out.set("endpoint", spec.endpoint ? Value(*spec.endpoint) : Value(nullptr));
  out.set("input_cost_per_1k", spec.input_cost_per_1k ? Value(*spec.input_cost_per_1k) : Value(nullptr));
  out.set("output_cost_per_1k", spec.output_cost_per_1k ? Value(*spec.output_cost_per_1k) : Value(nullptr));
  out.set("tool_calling", spec.tool_calling);
  out.set("vision", spec.vision);
  out.set("thinking", spec.thinking);
  out.set("max_input_tokens", spec.max_input_tokens);
  out.set("max_output_tokens", spec.max_output_tokens);
  Value efforts = Value::array();
  for (const auto& e : spec.supports_reasoning_effort) efforts.push_back(Value(e));
  out.set("supports_reasoning_effort", efforts);
  out.set("reasoning_effort_format",
          spec.reasoning_effort_format ? Value(*spec.reasoning_effort_format) : Value(nullptr));
  out.set("default_reasoning_effort",
          spec.default_reasoning_effort ? Value(*spec.default_reasoning_effort) : Value(nullptr));
  return out;
}

} // namespace iws::api
