#pragma once
#include <cstdint>
#include <optional>
#include <string>
#include <vector>

#include "iws_ui/core/json.h"
#include "iws_ui/core/result.h"

// Typed API structs and validators (INV 3, TECH 8.4).
namespace iws::api {

using iws::core::Result;
namespace json = ::iws::core::json;

struct ModelProfile {
  std::string id;
  std::string name;
  std::string provider;
  std::string model;
  std::string model_name;
  std::string api_type;
  std::string default_reasoning_effort;
  std::vector<std::string> supports_reasoning_effort;
};

struct UnavailableProfile {
  std::string profile_file;
  std::string reason_code;
};

struct RuntimeInfo {
  std::vector<std::string> channels;
  std::string default_channel;
  std::string provider;
  std::string model;
  std::string default_model_profile_id;
  std::vector<ModelProfile> model_profiles;
  std::vector<UnavailableProfile> unavailable_model_profiles;
};

struct SessionSummary {
  std::string session_id;
  std::string title;
  int64_t created_at_unix_ms = 0;
  int64_t updated_at_unix_ms = 0;
};

struct Project {
  std::string project_id;
  std::string name;
};

struct Outcome {
  int version = 1;
  std::string status;
  std::string reason_code;
};

struct ChatMessage {
  std::string message_id;
  std::string session_id;
  std::string role; // user | assistant
  std::string content;
  int64_t created_at_unix_ms = 0;
  std::optional<Outcome> outcome;
};

struct TurnError {
  std::string code;
  std::string message;
};

struct TurnEnvelope {
  int version = 1;
  Outcome outcome;
  ChatMessage message;
  std::optional<TurnError> error;
};

struct Approval {
  std::string id;
  std::string tool;
  std::string authority;
  std::string input;
  json::Value arguments;
  bool has_input = false;
  bool has_arguments = false;
};

struct TraceEvent {
  std::string id;
  std::string tool;
  std::string input;
  std::string status; // running | completed | failed | denied | interrupted
  std::string result;
};

struct TraceNote {
  int64_t round = 0;
  std::string text;
};

struct IncidenceEvent {
  std::string node;
  std::string channel;
  std::string stage;
  std::string from_channel;
  std::string edge;
};

struct IncidenceRoute {
  std::string from;
  std::string to;
  std::string edge;
  std::string mode;
};

struct IncidenceGraph {
  bool present = false;
  std::string node;
  std::vector<std::string> channels;
  std::vector<IncidenceRoute> routes;
  bool truncated = false;
};

struct Incidence {
  bool present = false;
  bool ipp_incidence = false;
  bool truncated = false;
  std::vector<IncidenceEvent> events;
  IncidenceGraph graph;
};

struct TurnTrace {
  std::string turn_id;
  std::optional<Incidence> incidence;
  int64_t model_round = 0;
  int64_t max_rounds = 0;
  int64_t tool_calls = 0;
  int64_t max_tool_calls = 0;
  std::vector<TraceNote> notes;
  std::vector<TraceEvent> events;
};

struct ToolActivity : TurnTrace {
  bool active = false;
  std::optional<Approval> approval;
};

struct TurnDiagnosticsEntry {
  std::string message_id;
  TurnTrace diagnostics;
};

struct Capability {
  std::string id;
  bool enabled = false;
  bool available = false;
};

struct ArsenalInventoryItem {
  std::string folder;
  std::string capability;
  bool declares_node = false;
  bool available = false;
  bool enabled = false;
};

struct CapabilityRunResult {
  std::string text;
  std::string markdown;
  std::string error;
  bool has_error = false;
  bool review_required = false;
};

struct Guardrails {
  int64_t max_tool_calls = 0;
  int64_t max_rounds = 0;
};

struct BackendSpec {
  std::string provider;
  std::string model;
  std::string model_name;
  std::string api_type;
  std::optional<std::string> endpoint;
  std::optional<std::string> reasoning_effort_format;
  std::optional<std::string> default_reasoning_effort;
  std::optional<double> input_cost_per_1k;
  std::optional<double> output_cost_per_1k;
  std::vector<std::string> supports_reasoning_effort;
  bool tool_calling = false;
  bool vision = false;
  bool thinking = false;
  int64_t max_input_tokens = 0;
  int64_t max_output_tokens = 0;
};

struct ManagedBackend {
  std::string id;
  std::string name;
  BackendSpec backend;
  bool key_configured = false;
};

struct AutomationRun {
  std::string id;
  std::string status; // running | completed | failed | cancelled
  std::string session_id;
  std::string summary;
  int64_t started_at_unix_ms = 0;
  std::optional<int64_t> finished_at_unix_ms;
};

struct AutomationInput {
  std::string name;
  std::string prompt;
  std::string channel_id;
  std::string model_profile_id;
  std::string trigger = "manual"; // manual | daily
  std::string schedule_time;
  std::string folder_path;
  std::string mode = "interactive"; // interactive | plan | autopilot
  std::string permission_mode = "assisted"; // manual | assisted | allow_all
  bool enabled = true;
  bool has_channel_id = false;
  bool has_model_profile_id = false;
  bool has_schedule_time = false;
  bool has_folder_path = false;
};

struct Automation : AutomationInput {
  std::string id;
  std::string project_id;
  std::string last_scheduled_date;
  std::vector<AutomationRun> run_history;
};

// ---- Parsers (validators) ------------------------------------------------
Result<RuntimeInfo> parse_runtime(const json::Value& v);
Result<SessionSummary> parse_session_summary(const json::Value& v);
Result<std::vector<SessionSummary>> parse_session_list(const json::Value& v);
Result<Project> parse_project(const json::Value& v);
Result<std::vector<Project>> parse_project_list(const json::Value& v);
Result<ChatMessage> parse_chat_message(const json::Value& v);
Result<std::vector<ChatMessage>> parse_chat_messages(const json::Value& v);
Result<TurnEnvelope> parse_turn_envelope(const json::Value& v);
Result<ToolActivity> parse_tool_activity(const json::Value& v);
Result<std::vector<TurnDiagnosticsEntry>> parse_turn_diagnostics(const json::Value& v);
Result<std::vector<Capability>> parse_capabilities(const json::Value& v);
Result<std::vector<ArsenalInventoryItem>> parse_arsenal_inventory(const json::Value& v);
Result<CapabilityRunResult> parse_capability_run(const json::Value& v);
Result<Guardrails> parse_guardrails(const json::Value& v);
Result<std::vector<ManagedBackend>> parse_backends(const json::Value& v);
Result<std::vector<Automation>> parse_automations(const json::Value& v);
Result<Automation> parse_automation(const json::Value& v);
Result<std::vector<std::string>> parse_string_list(const json::Value& v);

json::Value automation_input_to_json(const AutomationInput& input);
json::Value backend_spec_to_json(const BackendSpec& spec);

bool valid_reason_code(std::string_view code);
bool valid_profile_file(std::string_view file);

} // namespace iws::api
