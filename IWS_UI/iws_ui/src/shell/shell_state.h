#pragma once
#include <optional>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>

#include "iws_ui/api/api_types.h"

// Shell state (INV 1 "Global state", TECH 6.4).
namespace iws::ui::shell {

// Sign-in token extraction from the auth field / launch URL (port of INV 1 "Token bootstrap").
// A `#token=` fragment wins, a plain token is accepted as is, any other URL yields "".
std::string token_from_launch_value(std::string_view raw);

struct PendingTurn {
  api::ChatMessage message;
  bool stopping = false;
  bool stop_requested = false;
  bool has_approval = false;
  std::string approval_turn_id;
  std::string approval_id;
  bool deciding = false;
  std::string approval_error;
};

struct Attachment {
  std::string view;           // "arsenal" | "spear" | ...
  std::string capability_id;  // tool id, e.g. "arsenal_ocr"
  std::string input;
};

struct HistoryDialogState {
  bool open = false;
  char action = 'r'; // 'c' create project, 'r' rename, 'm' move, 'd' delete
  bool is_project = false;
  std::string target_id;
  std::string target_name;
  std::string name_input;
  bool busy = false;
  std::string error;
};

struct CapabilityState {
  bool loaded = false;
  std::vector<api::Capability> capabilities;
  std::vector<api::ArsenalInventoryItem> inventory;
  bool inventory_loaded = false;
  std::string workbench_view; // view key currently open in the workbench ("" = none)
  std::string workbench_input;
  std::string workbench_error;
  std::string workbench_result;
  std::string workbench_markdown;
  std::string workbench_review;
  bool workbench_running = false;
  bool workbench_has_result = false;
  bool attaching = false;
};

struct AutomationsState {
  bool loaded = false;
  std::vector<api::Automation> items;
  std::vector<std::string> folders;
  bool folders_loaded = false;
  std::string starting_id;
  std::string editor_error;
  bool editor_open = false;
  std::string editing_id; // empty = new
  api::AutomationInput editor;
  bool editor_autofocus = false;
  std::string delete_id;
  std::string delete_name;
  bool delete_open = false;
};

struct BackendDialogState {
  int tab = 1; // 0 guardrails, 1 backends
  bool loaded_guardrails = false;
  api::Guardrails guardrails;
  std::string guardrails_status;
  bool loaded_backends = false;
  std::vector<api::ManagedBackend> backends;
  bool editor_open = false;
  std::string editing_id;
  api::BackendSpec spec;
  std::string api_key;
  std::string name;
  bool spec_touched = false;
  std::string editor_error;
  std::string remove_id;
  std::string remove_model;
  bool remove_open = false;
};

struct SiState {
  bool loaded = false;
  bool available = false;
  bool enabled = false;
  std::string protocol;
  struct Database {
    std::string database_key;
    std::string title;
    std::string collection;
    bool constructed = false;
    std::int64_t document_count = -1;
  };
  struct Utility {
    std::string id;
    std::string name;
    std::vector<std::string> operations;
    bool read_only = true;
  };
  std::vector<Database> databases;
  std::vector<Utility> utilities;
  struct Unavailable {
    std::string database_key;
    std::string title;
  };
  std::vector<Unavailable> unavailable;
  std::string filter;
  int tab = 0; // 0 corpora, 1 construct, 2 utilities
  std::string selected_key;
  int operation = 0; // 0 search, 1 read, 2 inspect, 3 verify
  std::string search_terms;
  std::string document_id;
  std::string error;
  bool running = false;
  std::string result_text;
  struct Hit {
    std::string si_id;
    std::string title;
    std::string excerpt;
  };
  std::vector<Hit> hits;
  bool has_hits = false;
  struct Reader {
    bool open = false;
    std::string id;
    std::string title;
    std::string markdown;
    std::string previous_id;
    std::string previous_title;
    std::string next_id;
    std::string next_title;
    struct Link {
      std::string href;
      std::string label;
      std::string direction;
      std::string target_id;
      std::string target_title;
    };
    std::vector<Link> links;
  } reader;
};

struct ShellState {
  // Data
  std::vector<api::SessionSummary> sessions;
  std::string active_session;
  std::vector<api::ChatMessage> messages;
  std::string draft;
  std::optional<api::RuntimeInfo> runtime;
  std::vector<api::Project> projects;
  std::string selected_project;
  std::vector<api::SessionSummary> project_sessions;
  bool project_sessions_loading = false;
  std::string project_sessions_error;

  // Composer choices
  std::string agent_channel;
  std::string model_profile_id;
  std::string reasoning_effort;
  std::string permission = "assisted";

  // Pending turns and attachments
  std::unordered_map<std::string, PendingTurn> pending_turns;
  std::unordered_map<std::string, Attachment> attachments;
  std::optional<api::ToolActivity> activity;
  std::string activity_session;
  std::unordered_map<std::string, api::TurnTrace> traces;

  // UI flags
  std::string view = "chat";
  std::string arsenal_subview;
  bool settings_open = false;
  std::string incidence_session;
  bool incidence_open = false;
  bool incidence_loaded = false;
  bool incidence_loading = false;
  std::string incidence_error;
  std::vector<api::TurnDiagnosticsEntry> incidence_entries;
  int history_revision = 0;
  bool busy = false;
  bool loading = true;
  std::string error;
  bool auth_required = false;
  bool service_ready = false;
  std::string auth_input;
  bool auth_connecting = false;
  bool auth_error_is_token = false;

  std::string sessions_search;

  CapabilityState capability;
  AutomationsState automations;
  BackendDialogState backend;
  SiState si;
  HistoryDialogState history_dialog;
};

} // namespace iws::ui::shell
