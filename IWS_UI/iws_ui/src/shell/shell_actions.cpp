#include <algorithm>
#include <cstdlib>

#include "capability_info.h"
#include "imgui.h"
#include "imgui_stdlib.h"
#include "iws_ui/core/log.h"
#include "iws_ui/core/strings.h"
#include "iws_ui/core/time.h"
#include "iws_ui/core/uuid.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/widgets/banner.h"
#include "shell.h"

namespace iws::ui::shell {

std::string token_from_launch_value(std::string_view raw) {
  std::string text = core::trim(raw);
  if (text.empty()) return {};
  const size_t hash = text.find("#token=");
  if (hash != std::string::npos) {
    std::string token = text.substr(hash + 7);
    const size_t amp = token.find('&');
    if (amp != std::string::npos) token.resize(amp);
    return token;
  }
  if (text.find("://") != std::string::npos) return {};
  return text;
}

std::string Shell::profile_label(const api::ModelProfile& profile) const {
  if (profile.provider == "deterministic" || profile.provider == "offline") return "Offline";
  const std::string model = !profile.model_name.empty() ? profile.model_name : profile.model;
  return profile.provider + " - " + model;
}

const api::ModelProfile* Shell::selected_profile() const {
  if (!state_.runtime) return nullptr;
  for (const auto& profile : state_.runtime->model_profiles) {
    if (profile.id == state_.model_profile_id) return &profile;
  }
  return nullptr;
}

std::string Shell::selected_provider() const {
  if (const auto* profile = selected_profile()) {
    if (!profile->provider.empty()) return profile->provider;
  }
  if (state_.runtime) return state_.runtime->provider.empty() ? "Unavailable" : state_.runtime->provider;
  return "Unavailable";
}

std::string Shell::selected_model() const {
  if (const auto* profile = selected_profile()) {
    const std::string model = !profile->model_name.empty() ? profile->model_name : profile->model;
    if (!model.empty()) return model;
  }
  if (state_.runtime) return state_.runtime->model.empty() ? "Model unavailable" : state_.runtime->model;
  return "Model unavailable";
}

PendingTurn* Shell::pending_turn(const std::string& session_id) {
  auto it = state_.pending_turns.find(session_id);
  return it == state_.pending_turns.end() ? nullptr : &it->second;
}

bool Shell::session_turn_in_progress(const std::string& session_id) const {
  return state_.pending_turns.find(session_id) != state_.pending_turns.end();
}

void Shell::startup() {
  state_.loading = true;
  jobs_.submit<std::string>(
      [this](const core::StopToken&) { return api_.health(); },
      [this](core::Result<std::string> result) {
        state_.service_ready = result.ok() && result.value() == "ready";
        if (!result.ok()) set_error("The local service is unavailable.");
        if (!token_.empty()) {
          state_.auth_connecting = true;
          const std::string token = token_;
          jobs_.submit<void>(
              [this, token](const core::StopToken&) { return api_.bootstrap(token); },
              [this](core::Result<void> result) {
                state_.auth_connecting = false;
                if (!token_.empty()) {
                  std::fill(token_.begin(), token_.end(), '\0');
                  token_.clear();
                }
                if (!result.ok()) {
                  state_.auth_required = true;
                  state_.loading = false;
                  const auto& err = result.error();
                  if (err.http_status == 401 || err.code == "UI_AUTH_REQUIRED") {
                    set_error("The launch link is invalid or expired. Use your configured sign-in "
                              "token or a fresh launch link.");
                  } else {
                    set_error(err.message.empty() ? "The local service is unavailable." : err.message);
                  }
                  return;
                }
                finish_sign_in();
              });
        } else {
          state_.auth_required = true;
          state_.loading = false;
        }
      });
}

void Shell::connect_with_token(std::string raw) {
  const std::string token = token_from_launch_value(raw);
  if (token.empty()) {
    set_error("Paste your configured sign-in token or a fresh launch link.");
    return;
  }
  state_.auth_connecting = true;
  state_.error.clear();
  jobs_.submit<void>(
      [this, token](const core::StopToken&) { return api_.bootstrap(token); },
      [this](core::Result<void> result) {
        state_.auth_connecting = false;
        if (!result.ok()) {
          if (result.error().http_status == 401 || result.error().code == "UI_AUTH_REQUIRED") {
            set_error("The launch link is invalid or expired. Use your configured sign-in token or "
                      "a fresh launch link.");
          } else {
            set_error(result.error().message.empty() ? "The local service is unavailable."
                                                     : result.error().message);
          }
          return;
        }
        state_.auth_required = false;
        state_.error.clear();
        finish_sign_in();
      });
}

void Shell::finish_sign_in() {
  state_.auth_required = false;
  state_.loading = true;
  state_.error.clear();
  jobs_.submit<api::RuntimeInfo>(
      [this](const core::StopToken&) { return api_.runtime(); },
      [this](core::Result<api::RuntimeInfo> result) {
        if (result.ok()) {
          state_.runtime = result.value();
          apply_runtime_defaults();
        } else if (result.error().http_status == 401) {
          state_.auth_required = true;
          state_.loading = false;
          set_error("The launch link is invalid or expired. Use your configured sign-in token or a "
                    "fresh launch link.");
          return;
        } else {
          set_error(result.error().message.empty() ? "The local service is unavailable."
                                                   : result.error().message);
        }
        refresh_workspace();
      });
}

void Shell::apply_runtime_defaults() {
  if (!state_.runtime) return;
  const auto& runtime = *state_.runtime;
  state_.agent_channel = runtime.default_channel;
  if (state_.model_profile_id.empty()) {
    if (!runtime.default_model_profile_id.empty()) {
      state_.model_profile_id = runtime.default_model_profile_id;
    } else if (!runtime.model_profiles.empty()) {
      state_.model_profile_id = runtime.model_profiles.front().id;
    }
  }
  // INV 1 #16: default reasoning effort rule.
  const api::ModelProfile* profile = selected_profile();
  if (profile) {
    const auto& supported = profile->supports_reasoning_effort;
    auto has = [&](const std::string& value) {
      return std::find(supported.begin(), supported.end(), value) != supported.end();
    };
    if (!profile->default_reasoning_effort.empty() && has(profile->default_reasoning_effort)) {
      state_.reasoning_effort = profile->default_reasoning_effort;
    } else if (has("medium")) {
      state_.reasoning_effort = "medium";
    } else if (!supported.empty()) {
      state_.reasoning_effort = supported.front();
    } else {
      state_.reasoning_effort.clear();
    }
  }
}

void Shell::refresh_workspace(const std::string& created_project_id) {
  jobs_.submit<std::vector<api::SessionSummary>>(
      [this](const core::StopToken&) { return api_.list_sessions(); },
      [this, created_project_id](core::Result<std::vector<api::SessionSummary>> result) {
        if (result.ok()) {
          state_.sessions = result.value();
        } else if (result.error().http_status == 401) {
          state_.auth_required = true;
          state_.loading = false;
          return;
        } else {
          set_error(result.error().message.empty() ? "The local service is unavailable."
                                                   : result.error().message);
        }
        state_.loading = false;
        state_.history_revision++;
        if (state_.active_session.empty() && !state_.sessions.empty()) {
          select_session(state_.sessions.front().session_id);
        } else if (!state_.active_session.empty()) {
          load_messages(state_.active_session);
        }
        jobs_.submit<std::vector<api::Project>>(
            [this](const core::StopToken&) { return api_.list_projects(); },
            [this, created_project_id](core::Result<std::vector<api::Project>> project_result) {
              if (project_result.ok()) {
                state_.projects = project_result.value();
                if (!created_project_id.empty()) state_.selected_project = created_project_id;
                if (!state_.selected_project.empty()) {
                  state_.project_sessions_loading = true;
                  const std::string pid = state_.selected_project;
                  jobs_.submit<std::vector<api::SessionSummary>>(
                      [this, pid](const core::StopToken&) { return api_.project_sessions(pid); },
                      [this](core::Result<std::vector<api::SessionSummary>> sessions) {
                        state_.project_sessions_loading = false;
                        if (sessions.ok()) {
                          state_.project_sessions = sessions.value();
                          state_.project_sessions_error.clear();
                        } else {
                          state_.project_sessions_error = sessions.error().message;
                        }
                      });
                }
              }
            });
      });
}

void Shell::select_session(const std::string& id) {
  state_.active_session = id;
  state_.view = "chat";
  state_.arsenal_subview.clear();
  state_.error.clear();
  state_.activity.reset();
  load_messages(id);
}

void Shell::load_messages(const std::string& id) {
  const uint64_t generation = ++message_generation_;
  jobs_.submit<std::vector<api::ChatMessage>>(
      [this, id](const core::StopToken&) { return api_.get_messages(id); },
      [this, id, generation](core::Result<std::vector<api::ChatMessage>> result) {
        if (generation != message_generation_) return; // stale response (INV 5 #17)
        if (state_.active_session != id) return;
        if (result.ok()) {
          state_.messages = result.value();
        } else if (result.error().http_status == 401) {
          state_.auth_required = true;
        } else {
          set_error(result.error().message);
        }
      });
}

void Shell::navigate(const std::string& view) {
  state_.view = view;
  state_.arsenal_subview.clear();
  state_.error.clear();
  history_menu_id_.clear();
  if (view == "automations" && !state_.automations.loaded) load_automations();
  if ((view == "arsenal" || view == "spear") && !state_.capability.loaded) {
    load_capabilities(view == "arsenal");
  }
  if (view == "iws_si" && !state_.si.loaded) load_si_catalog();
}

void Shell::create_session() {
  if (state_.busy || !state_.runtime) return;
  jobs_.submit<api::SessionSummary>(
      [this](const core::StopToken&) { return api_.create_session(); },
      [this](core::Result<api::SessionSummary> result) {
        if (!result.ok()) {
          if (result.error().http_status == 401) state_.auth_required = true;
          else set_error(result.error().message);
          return;
        }
        const api::SessionSummary session = result.value();
        state_.sessions.insert(state_.sessions.begin(), session);
        if (!state_.selected_project.empty()) {
          const std::string pid = state_.selected_project;
          jobs_.submit<void>(
              [this, session, pid](const core::StopToken&) {
                return api_.move_session(session.session_id, pid);
              },
              [](core::Result<void>) {});
        }
        select_session(session.session_id);
      });
}

void Shell::send_message() {
  const std::string content = core::trim(state_.draft);
  if (content.empty() || state_.busy || !state_.runtime || !state_.service_ready) return;

  state_.view = "chat";
  state_.error.clear();
  const std::string turn_id = core::uuid_v4();
  state_.draft.clear();

  const std::string existing_session = state_.active_session;
  PendingTurn pending;
  pending.message.message_id = turn_id;
  pending.message.session_id = existing_session;
  pending.message.role = "user";
  pending.message.content = content;
  pending.message.created_at_unix_ms = core::now_unix_ms();

  auto dispatch = [this, content, turn_id](const std::string& sid) {
    state_.busy = true;
    api::SendMessageRequest request;
    request.content = content;
    request.channel_id = state_.agent_channel;
    request.has_channel_id = !request.channel_id.empty();
    request.model_profile_id = state_.model_profile_id;
    request.has_model_profile_id = !request.model_profile_id.empty();
    request.reasoning_effort = state_.reasoning_effort;
    request.has_reasoning_effort = !request.reasoning_effort.empty();
    request.permission = state_.permission;
    request.has_permission = true;
    request.turn_id = turn_id;
    request.has_turn_id = true;
    if (auto it = state_.attachments.find(sid); it != state_.attachments.end()) {
      request.has_attachment = true;
      request.attachment_tool = it->second.capability_id;
      request.attachment_input = it->second.input;
    }
    jobs_.submit<api::TurnEnvelope>(
        [this, sid, request](const core::StopToken&) { return api_.send_message(sid, request); },
        [this, sid](core::Result<api::TurnEnvelope> result) {
          state_.busy = false;
          if (auto it = state_.pending_turns.find(sid); it != state_.pending_turns.end()) {
            state_.pending_turns.erase(it);
          }
          if (!result.ok()) {
            if (result.error().http_status == 401) state_.auth_required = true;
            else set_error(result.error().message.empty() ? "The local service is unavailable."
                                                          : result.error().message);
            return;
          }
          load_messages(sid);
        });
  };

  if (existing_session.empty()) {
    // Create the conversation first (INV 2.0 send flow step 2).
    jobs_.submit<api::SessionSummary>(
        [this](const core::StopToken&) { return api_.create_session(); },
        [this, pending, turn_id, dispatch](core::Result<api::SessionSummary> result) mutable {
          if (!result.ok()) {
            set_error(result.error().message);
            return;
          }
          const api::SessionSummary session = result.value();
          state_.sessions.insert(state_.sessions.begin(), session);
          select_session(session.session_id);
          state_.pending_turns[session.session_id] = pending;
          dispatch(session.session_id);
        });
    return;
  }
  PendingTurn optimistic = pending;
  optimistic.message.session_id = existing_session;
  state_.pending_turns[existing_session] = optimistic;
  dispatch(existing_session);
}

void Shell::stop_turn(const std::string& session_id) {
  auto* pending = pending_turn(session_id);
  if (!pending || pending->stop_requested) return;
  pending->stopping = true;
  const std::string turn_id = pending->message.message_id;
  auto attempts = std::make_shared<int>(0);
  auto attempt = std::make_shared<std::function<void()>>();
  *attempt = [this, session_id, turn_id, attempts, attempt]() {
    if (++(*attempts) > 6) return;
    jobs_.submit<void>(
        [this, session_id, turn_id](const core::StopToken&) {
          return api_.cancel_turn(session_id, turn_id);
        },
        [this, attempt](core::Result<void> result) {
          if (!result.ok() && result.error().http_status == 404 && *attempt) {
            timers_.after(0.35, *attempt);
          }
        });
  };
  (*attempt)();
}

void Shell::decide_approval(const std::string& session_id, const std::string& turn_id,
                            const std::string& approval_id, bool allow) {
  auto* pending = pending_turn(session_id);
  if (!pending) return;
  pending->deciding = true;
  jobs_.submit<void>(
      [this, session_id, turn_id, approval_id, allow](const core::StopToken&) {
        return api_.decide_tool(session_id, turn_id, approval_id, allow);
      },
      [this, session_id, allow](core::Result<void> result) {
        auto* p = pending_turn(session_id);
        if (!p) return;
        p->deciding = false;
        if (!result.ok()) {
          p->approval_error = result.error().message;
        } else if (allow || !allow) {
          p->has_approval = false;
        }
      });
}

void Shell::poll_activity() {
  if (state_.view != "chat" || state_.active_session.empty() || activity_in_flight_) return;
  const std::string session_id = state_.active_session;
  const bool turn_running = session_turn_in_progress(session_id);
  const bool has_attachment = state_.attachments.find(session_id) != state_.attachments.end();
  if (!turn_running && !has_attachment && !state_.activity) return;
  activity_in_flight_ = true;
  jobs_.submit<api::ToolActivity>(
      [this, session_id](const core::StopToken&) { return api_.tool_activity(session_id); },
      [this, session_id](core::Result<api::ToolActivity> result) {
        activity_in_flight_ = false;
        if (state_.active_session != session_id) return;
        if (!result.ok()) return;
        state_.activity = result.value();
        state_.activity_session = session_id;
        if (auto* p = pending_turn(session_id); p && result->approval.has_value()) {
          p->has_approval = true;
          p->approval_id = result->approval->id;
          p->approval_turn_id = result->turn_id;
        }
      });
}

// ---------------------------------------------------------------------------
// Capabilities (INV 2.3 - 2.4)
// ---------------------------------------------------------------------------
void Shell::load_capabilities(bool also_inventory) {
  jobs_.submit<std::vector<api::Capability>>(
      [this](const core::StopToken&) { return api_.capabilities(); },
      [this, also_inventory](core::Result<std::vector<api::Capability>> result) {
        if (result.ok()) {
          state_.capability.capabilities = result.value();
          state_.capability.loaded = true;
        } else {
          set_error(result.error().message);
        }
        if (also_inventory) {
          jobs_.submit<std::vector<api::ArsenalInventoryItem>>(
              [this](const core::StopToken&) { return api_.arsenal_inventory(); },
              [this](core::Result<std::vector<api::ArsenalInventoryItem>> inv) {
                if (inv.ok()) {
                  state_.capability.inventory = inv.value();
                  state_.capability.inventory_loaded = true;
                }
              });
        }
      });
}

void Shell::run_capability(const std::string& view_key) {
  const CapabilityInfo* info = capability_info_for(view_key.c_str());
  if (!info) return;
  const std::string input = state_.capability.workbench_input;
  state_.capability.workbench_running = true;
  state_.capability.workbench_error.clear();
  jobs_.submit<api::CapabilityRunResult>(
      [this, tool = std::string(info->tool_id), input](const core::StopToken&) {
        return api_.run_capability(tool, input);
      },
      [this](core::Result<api::CapabilityRunResult> result) {
        state_.capability.workbench_running = false;
        if (!result.ok()) {
          state_.capability.workbench_error = result.error().message;
          return;
        }
        state_.capability.workbench_has_result = true;
        const auto& run = result.value();
        if (run.has_error) {
          state_.capability.workbench_error = run.error;
          return;
        }
        state_.capability.workbench_result = run.text;
        state_.capability.workbench_markdown = run.markdown;
        state_.capability.workbench_review = run.review_required ? "Review required" : "";
      });
}

void Shell::attach_capability(const std::string& view_key) {
  const CapabilityInfo* info = capability_info_for(view_key.c_str());
  if (!info) return;
  const std::string session_id = state_.active_session;
  if (session_id.empty()) return;
  Attachment attachment;
  attachment.view = view_key;
  attachment.capability_id = info->tool_id;
  attachment.input = state_.capability.workbench_input;
  if (std::string(view_key) == "spear" && attachment.input.empty()) attachment.input = "overview";
  state_.attachments[session_id] = attachment;
  state_.view = "chat";
  state_.arsenal_subview.clear();
}

void Shell::detach_capability() {
  if (state_.active_session.empty()) return;
  state_.attachments.erase(state_.active_session);
}

// ---------------------------------------------------------------------------
// Automations (INV 2.2)
// ---------------------------------------------------------------------------
void Shell::load_automations() {
  jobs_.submit<std::vector<api::Automation>>(
      [this](const core::StopToken&) { return api_.automations(); },
      [this](core::Result<std::vector<api::Automation>> result) {
        if (result.ok()) {
          state_.automations.items = result.value();
          state_.automations.loaded = true;
        } else {
          set_error(result.error().message);
        }
        jobs_.submit<std::vector<std::string>>(
            [this](const core::StopToken&) { return api_.automation_folders(); },
            [this](core::Result<std::vector<std::string>> folders) {
              if (folders.ok()) {
                state_.automations.folders = folders.value();
                state_.automations.folders_loaded = true;
              }
            });
      });
}

void Shell::save_automation_editor() {
  auto& ed = state_.automations;
  if (ed.editor.name.empty()) {
    ed.editor_error = "Name is required.";
    return;
  }
  if (ed.editor.prompt.empty()) {
    ed.editor_error = "Instructions are required.";
    return;
  }
  if (ed.editor.trigger == "daily" &&
      !(ed.editor.mode == "autopilot" && ed.editor.permission_mode == "allow_all")) {
    ed.editor_error =
        "Daily schedules require Autopilot and Approve all so they can run without an interactive "
        "approval dialog.";
    return;
  }
  ed.editor_error.clear();
  api::AutomationInput input = ed.editor;
  const std::string existing = ed.editing_id;
  jobs_.submit<api::Automation>(
      [this, input, existing](const core::StopToken&) { return api_.save_automation(input, existing); },
      [this](core::Result<api::Automation> result) {
        if (!result.ok()) {
          state_.automations.editor_error = result.error().message;
          return;
        }
        state_.automations.editor_open = false;
        state_.automations.editing_id.clear();
        load_automations();
      });
}

void Shell::run_automation(const std::string& id) {
  api::Automation automation;
  bool found = false;
  for (const auto& item : state_.automations.items) {
    if (item.id == id) {
      automation = item;
      found = true;
      break;
    }
  }
  if (!found) return;
  state_.automations.starting_id = id;
  state_.view = "chat";
  state_.error.clear();
  const std::string turn_id = core::uuid_v4();
  jobs_.submit<api::SessionSummary>(
      [this](const core::StopToken&) { return api_.create_session(); },
      [this, automation, turn_id](core::Result<api::SessionSummary> created) {
        state_.automations.starting_id.clear();
        if (!created.ok()) {
          set_error(created.error().message);
          return;
        }
        const api::SessionSummary session = created.value();
        state_.sessions.insert(state_.sessions.begin(), session);
        PendingTurn pending;
        pending.message.message_id = turn_id;
        pending.message.session_id = session.session_id;
        pending.message.role = "user";
        pending.message.content = automation.prompt;
        pending.message.created_at_unix_ms = core::now_unix_ms();
        state_.pending_turns[session.session_id] = pending;
        state_.active_session = session.session_id;
        load_messages(session.session_id);
        jobs_.submit<api::TurnEnvelope>(
            [this, id = automation.id, session, turn_id](const core::StopToken&) {
              return api_.run_automation(id, session.session_id, turn_id);
            },
            [this, session_id = session.session_id](core::Result<api::TurnEnvelope> result) {
              if (state_.pending_turns.erase(session_id) > 0) {
                load_messages(session_id);
              }
              if (!result.ok()) set_error(result.error().message);
            });
      });
}

// ---------------------------------------------------------------------------
// Backend dialog (INV 2.5)
// ---------------------------------------------------------------------------
void Shell::load_guardrails() {
  jobs_.submit<api::Guardrails>(
      [this](const core::StopToken&) { return api_.guardrails(); },
      [this](core::Result<api::Guardrails> result) {
        if (result.ok()) {
          state_.backend.guardrails = result.value();
          state_.backend.loaded_guardrails = true;
        }
      });
}

void Shell::load_backends() {
  jobs_.submit<std::vector<api::ManagedBackend>>(
      [this](const core::StopToken&) { return api_.backends(); },
      [this](core::Result<std::vector<api::ManagedBackend>> result) {
        if (result.ok()) {
          state_.backend.backends = result.value();
          state_.backend.loaded_backends = true;
        }
      });
}

void Shell::save_backend_editor() {
  auto& backend_state = state_.backend;
  api::SaveBackendRequest request;
  request.id = backend_state.editing_id;
  request.name = backend_state.name;
  request.backend = backend_state.spec;
  if (!backend_state.api_key.empty()) {
    request.has_api_key = true;
    request.api_key = backend_state.api_key;
  }
  jobs_.submit<std::string>(
      [this, request](const core::StopToken&) { return api_.save_backend(request); },
      [this](core::Result<std::string> result) {
        state_.backend.api_key.clear();
        if (!result.ok()) {
          state_.backend.editor_error = result.error().message;
          return;
        }
        state_.backend.editor_open = false;
        state_.backend.editing_id.clear();
        load_backends();
      });
}

// ---------------------------------------------------------------------------
// SI workbench (INV 2.6)
// ---------------------------------------------------------------------------
void Shell::load_si_catalog() {
  auto& si = state_.si;
  si.error.clear();
  jobs_.submit<std::vector<api::Capability>>(
      [this](const core::StopToken&) { return api_.capabilities(); },
      [this](core::Result<std::vector<api::Capability>> result) {
        auto& si = state_.si;
        if (result.ok()) {
          si.available = false;
          for (const auto& cap : result.value()) {
            if (cap.id == "iws_si") {
              si.available = true;
              si.enabled = cap.enabled;
            }
          }
        }
        if (!si.available) {
          si.error = "The local SI router is not available.";
          si.loaded = true;
          return;
        }
        jobs_.submit<api::CapabilityRunResult>(
            [this](const core::StopToken&) {
              return api_.run_capability("iws_si", "{\"action\":\"catalog\"}");
            },
            [this](core::Result<api::CapabilityRunResult> run) {
              auto& si = state_.si;
              si.loaded = true;
              if (!run.ok() || run->has_error) {
                si.error = run.ok() ? run->error : run.error().message;
                return;
              }
              auto parsed = core::json::parse(!run->text.empty() ? run->text : "{}");
              if (!parsed.ok() || !parsed->is_object()) {
                si.error = "The local SI router is not available.";
                return;
              }
              si.protocol = parsed->find("protocol") && parsed->find("protocol")->is_string()
                                ? parsed->find("protocol")->as_string()
                                : "";
              si.databases.clear();
              si.utilities.clear();
              si.unavailable.clear();
              if (const auto* dbs = parsed->find("databases"); dbs && dbs->is_array()) {
                for (const auto& db : dbs->items()) {
                  SiState::Database database;
                  database.database_key =
                      db.find("database_key") && db.find("database_key")->is_string()
                          ? db.find("database_key")->as_string()
                          : "";
                  database.title = db.find("title") && db.find("title")->is_string()
                                       ? db.find("title")->as_string()
                                       : "";
                  database.constructed = db.find("constructed") && db.find("constructed")->is_bool() &&
                                         db.find("constructed")->as_bool();
                  if (const auto* count = db.find("document_count"); count && count->is_number()) {
                    database.document_count = count->as_int();
                  }
                  si.databases.push_back(std::move(database));
                }
              }
              if (const auto* utils = parsed->find("utilities"); utils && utils->is_array()) {
                for (const auto& util : utils->items()) {
                  SiState::Utility utility;
                  utility.id = util.find("id") && util.find("id")->is_string()
                                   ? util.find("id")->as_string()
                                   : "";
                  utility.name = util.find("name") && util.find("name")->is_string()
                                     ? util.find("name")->as_string()
                                     : "";
                  if (const auto* ops = util.find("operations"); ops && ops->is_array()) {
                    for (const auto& op : ops->items()) {
                      if (op.is_string()) utility.operations.push_back(op.as_string());
                    }
                  }
                  si.utilities.push_back(std::move(utility));
                }
              }
              bool all_constructed = !si.databases.empty();
              for (const auto& db : si.databases) {
                if (!db.constructed) all_constructed = false;
              }
              if (all_constructed && si.tab == 0 && si.databases.empty() == false) si.tab = 1;
            });
      });
}

void Shell::run_si_operation() {
  auto& si = state_.si;
  if (si.selected_key.empty()) return;
  std::string action = "search";
  std::string payload;
  switch (si.operation) {
    case 0: {
      action = "search";
      std::string query = "\"";
      for (const char c : si.search_terms) {
        if (c == '"') query += "\"\"";
        else query.push_back(c);
      }
      query += "\"";
      payload = "{\"action\":\"search\",\"database_key\":\"" + si.selected_key +
                "\",\"query\":" + core::json::Value(query).dump() + "}";
      break;
    }
    case 1:
      action = "reader";
      payload = "{\"action\":\"reader\",\"database_key\":\"" + si.selected_key +
                "\",\"selector\":" + core::json::Value(si.document_id).dump() + "}";
      break;
    case 2:
      action = "inspect";
      payload = "{\"action\":\"inspect\",\"database_key\":\"" + si.selected_key + "\"}";
      break;
    default:
      action = "verify";
      payload = "{\"action\":\"verify\",\"database_key\":\"" + si.selected_key + "\"}";
      break;
  }
  si.running = true;
  si.error.clear();
  si.has_hits = false;
  jobs_.submit<api::CapabilityRunResult>(
      [this, payload](const core::StopToken&) { return api_.run_capability("iws_si", payload); },
      [this, action](core::Result<api::CapabilityRunResult> run) {
        auto& si = state_.si;
        si.running = false;
        if (!run.ok() || run->has_error) {
          si.result_text = run.ok() ? run->error : run.error().message;
          return;
        }
        si.result_text = run->text;
        auto parsed = core::json::parse(run->text);
        if (action == "search" && parsed.ok() && parsed->is_object()) {
          const auto* ok = parsed->find("ok");
          const auto* result = parsed->find("result");
          if (ok && ok->is_bool() && ok->as_bool() && result && result->is_array()) {
            si.hits.clear();
            for (const auto& hit : result->items()) {
              SiState::Hit entry;
              entry.si_id = hit.find("si_id") && hit.find("si_id")->is_string()
                                ? hit.find("si_id")->as_string()
                                : "";
              entry.title = hit.find("title") && hit.find("title")->is_string()
                                ? hit.find("title")->as_string()
                                : "";
              entry.excerpt = hit.find("excerpt") && hit.find("excerpt")->is_string()
                                  ? hit.find("excerpt")->as_string()
                                  : "";
              si.hits.push_back(std::move(entry));
            }
            si.has_hits = true;
          }
        }
        if (action == "reader" && parsed.ok() && parsed->is_object()) {
          const auto* id = parsed->find("id");
          const auto* title = parsed->find("title");
          const auto* markdown = parsed->find("markdown");
          if (id && id->is_string() && markdown && markdown->is_string()) {
            si.reader.open = true;
            si.reader.id = id->as_string();
            si.reader.title = title && title->is_string() ? title->as_string() : "";
            si.reader.markdown = markdown->as_string();
            si.reader.links.clear();
            if (const auto* links = parsed->find("links"); links && links->is_array()) {
              for (const auto& l : links->items()) {
                SiState::Reader::Link link;
                link.href = l.find("href") && l.find("href")->is_string() ? l.find("href")->as_string() : "";
                link.label = l.find("label") && l.find("label")->is_string() ? l.find("label")->as_string() : "";
                link.direction = l.find("direction") && l.find("direction")->is_string()
                                     ? l.find("direction")->as_string()
                                     : "";
                if (const auto* target = l.find("target"); target && target->is_object()) {
                  link.target_id = target->find("id") && target->find("id")->is_string()
                                       ? target->find("id")->as_string()
                                       : "";
                  link.target_title = target->find("title") && target->find("title")->is_string()
                                          ? target->find("title")->as_string()
                                          : "";
                }
                si.reader.links.push_back(std::move(link));
              }
            }
          }
        }
      });
}

void Shell::open_si_document(const std::string& selector) {
  auto& si = state_.si;
  if (si.selected_key.empty()) return;
  const std::string payload = "{\"action\":\"reader\",\"database_key\":\"" + si.selected_key +
                              "\"" +
                              (selector.empty() ? std::string()
                                                : ",\"selector\":" + core::json::Value(selector).dump()) +
                              "}";
  si.running = true;
  jobs_.submit<api::CapabilityRunResult>(
      [this, payload](const core::StopToken&) { return api_.run_capability("iws_si", payload); },
      [this](core::Result<api::CapabilityRunResult> run) {
        auto& si = state_.si;
        si.running = false;
        if (!run.ok() || run->has_error) {
          si.error = run.ok() ? run->error : run.error().message;
          return;
        }
        auto parsed = core::json::parse(run->text);
        if (!parsed.ok() || !parsed->is_object()) return;
        const auto* id = parsed->find("id");
        const auto* markdown = parsed->find("markdown");
        if (!id || !id->is_string() || !markdown || !markdown->is_string()) return;
        si.reader.open = true;
        si.reader.id = id->as_string();
        si.reader.title = parsed->find("title") && parsed->find("title")->is_string()
                              ? parsed->find("title")->as_string()
                              : "";
        si.reader.markdown = markdown->as_string();
      });
}

// ---------------------------------------------------------------------------
// History dialogs (INV 2.1)
// ---------------------------------------------------------------------------
void Shell::apply_history_dialog() {
  auto& dlg = state_.history_dialog;
  if (dlg.busy) return;
  const std::string name = core::trim(dlg.name_input);
  if (dlg.action == 'c') {
    if (name.empty()) return;
    dlg.busy = true;
    jobs_.submit<api::Project>(
        [this, name](const core::StopToken&) { return api_.create_project(name); },
        [this](core::Result<api::Project> result) {
          state_.history_dialog.busy = false;
          if (!result.ok()) {
            state_.history_dialog.error = result.error().message;
            return;
          }
          state_.history_dialog.open = false;
          refresh_workspace(result.value().project_id);
        });
    return;
  }
  if (dlg.action == 'r') {
    if (name.empty()) return;
    dlg.busy = true;
    const std::string id = dlg.target_id;
    const bool is_project = dlg.is_project;
    jobs_.submit<void>(
        [this, id, name, is_project](const core::StopToken&) {
          return is_project ? api_.rename_project(id, name) : api_.rename_session(id, name);
        },
        [this](core::Result<void> result) {
          state_.history_dialog.busy = false;
          if (!result.ok()) {
            state_.history_dialog.error = result.error().message;
            return;
          }
          state_.history_dialog.open = false;
          refresh_workspace();
        });
    return;
  }
  if (dlg.action == 'm') {
    dlg.busy = true;
    const std::string id = dlg.target_id;
    const std::optional<std::string> project =
        dlg.name_input.empty() ? std::nullopt : std::optional<std::string>(dlg.name_input);
    jobs_.submit<void>(
        [this, id, project](const core::StopToken&) { return api_.move_session(id, project); },
        [this](core::Result<void> result) {
          state_.history_dialog.busy = false;
          if (!result.ok()) {
            state_.history_dialog.error = result.error().message;
            return;
          }
          state_.history_dialog.open = false;
          refresh_workspace();
        });
    return;
  }
  if (dlg.action == 'd') {
    dlg.busy = true;
    const std::string id = dlg.target_id;
    const bool is_project = dlg.is_project;
    jobs_.submit<void>(
        [this, id, is_project](const core::StopToken&) {
          return is_project ? api_.delete_project(id) : api_.delete_session(id);
        },
        [this, id, is_project](core::Result<void> result) {
          state_.history_dialog.busy = false;
          if (!result.ok()) {
            state_.history_dialog.error = result.error().message;
            return;
          }
          state_.history_dialog.open = false;
          if (!is_project && state_.active_session == id) {
            state_.active_session.clear();
            state_.messages.clear();
          }
          refresh_workspace();
        });
  }
}

} // namespace iws::ui::shell
