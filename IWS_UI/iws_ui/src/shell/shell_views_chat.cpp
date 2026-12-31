#include <algorithm>
#include <cmath>

#include "capability_info.h"
#include "imgui.h"
#include "imgui_stdlib.h"
#include "iws_ui/core/log.h"
#include "iws_ui/core/strings.h"
#include "iws_ui/core/time.h"
#include "iws_ui/markdown/markdown_view.h"
#include "iws_ui/platform/clipboard.h"
#include "iws_ui/theme/icons.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"
#include "iws_ui/widgets/badges.h"
#include "iws_ui/widgets/banner.h"
#include "iws_ui/widgets/buttons.h"
#include "iws_ui/widgets/card.h"
#include "iws_ui/widgets/dialog.h"
#include "iws_ui/widgets/progress.h"
#include "iws_ui/widgets/text.h"
#include "shell.h"

namespace iws::ui::shell {
namespace {

using namespace iws::theme;

const char* outcome_label(const std::string& status) {
  if (status == "completed") return "Completed";
  if (status == "escalated") return "Needs input";
  if (status == "cancelled") return "Cancelled";
  if (status == "budget_exhausted") return "Budget exhausted";
  if (status == "failed") return "Failed";
  return "";
}

widgets::PillTone outcome_tone(const std::string& status) {
  if (status == "completed") return widgets::PillTone::Ok;
  if (status == "escalated") return widgets::PillTone::Warn;
  if (status == "cancelled" || status == "budget_exhausted") return widgets::PillTone::Neutral;
  return widgets::PillTone::Error;
}

std::string approval_phase(const api::ToolActivity& activity) {
  if (activity.approval.has_value()) return "Waiting for approval";
  if (activity.active) {
    if (activity.tool_calls > 0) return "Running tool";
    if (activity.model_round > 0) return "Waiting for model";
    return "Starting turn";
  }
  return "Activity recorded";
}

void avatar_circle(ImU32 color, const char* text) {
  const ImVec2 p = ImGui::GetCursorScreenPos();
  const float d = dp(28);
  ImDrawList* dl = ImGui::GetWindowDrawList();
  dl->AddCircleFilled(p + ImVec2(d * 0.5f, d * 0.5f), d * 0.5f, color);
  const ImVec2 ts = ImGui::CalcTextSize(text);
  dl->AddText(p + ImVec2((d - ts.x) * 0.5f, (d - ts.y) * 0.5f), IM_COL32_WHITE, text);
  ImGui::Dummy(ImVec2(d, d));
}

void avatar_sparkles() {
  const ImVec2 p = ImGui::GetCursorScreenPos();
  const float d = dp(28);
  ImDrawList* dl = ImGui::GetWindowDrawList();
  dl->AddRectFilled(p, p + ImVec2(d, d), colors::mint, dp(8));
  draw_icon(dl, Icon::Sparkles, p + ImVec2(d * 0.5f, d * 0.5f), dp(16), colors::green);
  ImGui::Dummy(ImVec2(d, d));
}

} // namespace

void Shell::draw_chat() {
  const std::string session_id = state_.active_session;
  const bool has_attachment = state_.attachments.find(session_id) != state_.attachments.end();
  const float pad = dp(24);
  ImGui::Dummy(ImVec2(0, dp(4)));
  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginGroup();

  // Heading
  const api::SessionSummary* active_summary = nullptr;
  for (const auto& session : state_.sessions) {
    if (session.session_id == state_.active_session) active_summary = &session;
  }
  widgets::Eyebrow("PRIVATE SESSION");
  const std::string title =
      active_summary && !active_summary->title.empty() ? active_summary->title : "A clear place to think";
  widgets::Heading(1, title.c_str());
  ImGui::SameLine();
  if (widgets::Button("Refresh", widgets::ButtonKind::Quiet)) {
    refresh_workspace();
    if (!state_.active_session.empty()) load_messages(state_.active_session);
  }
  ImGui::EndGroup();

  const float available_w = ImGui::GetContentRegionAvail().x - pad * 2;
  const float workbench_w = has_attachment ? std::max(dp(250), available_w * 0.44f) : 0.0f;
  const float chat_w = has_attachment ? available_w - workbench_w - dp(16) : available_w;

  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginChild("##chat-column", ImVec2(chat_w, 0), ImGuiChildFlags_None,
                    ImGuiWindowFlags_NoSavedSettings);
  {
    // ---- transcript ------------------------------------------------------
    const float footer_reserve = dp(190);
    ImGui::BeginChild("##transcript", ImVec2(0, ImGui::GetContentRegionAvail().y - footer_reserve),
                      ImGuiChildFlags_None, ImGuiWindowFlags_NoSavedSettings);
    const bool at_bottom =
        ImGui::GetScrollY() >= ImGui::GetScrollMaxY() - dp(40) || ImGui::GetScrollMaxY() <= 0.0f;

    if (state_.loading) {
      widgets::LoadingBar(-1.0f, ImGui::GetContentRegionAvail().x);
      widgets::MutedText("Loading local workspace");
    } else if (state_.messages.empty() && !session_turn_in_progress(session_id)) {
      // Empty state
      ImGui::Dummy(ImVec2(0, dp(40)));
      widgets::Eyebrow(state_.agent_channel.empty() ? "ASSISTANT"
                                                    : core::to_upper(state_.agent_channel).c_str());
      widgets::Heading(2, "What are you working through?");
      widgets::MutedText("Conversation history is saved in this local profile.");
      ImGui::Spacing();
      if (widgets::Button("Organize my next steps", widgets::ButtonKind::Quiet)) {
        state_.draft = "Help me organize my next steps.";
      }
      ImGui::SameLine();
      if (widgets::Button("Clarify a problem", widgets::ButtonKind::Quiet)) {
        state_.draft = "Summarize the problem I am trying to solve.";
      }
    }

    for (const auto& message : state_.messages) {
      const bool is_assistant = message.role == "assistant";
      ImGui::PushID(message.message_id.c_str());
      ImGui::BeginGroup();
      if (is_assistant) avatar_sparkles();
      else avatar_circle(colors::avatar_user, "L");
      ImGui::SameLine();
      ImGui::BeginGroup();
      ImGui::TextUnformatted(is_assistant ? "Assistant" : "You");
      ImGui::SameLine();
      widgets::MonoMuted(core::format_h_mm(message.created_at_unix_ms).c_str());
      if (message.outcome) {
        const char* label = outcome_label(message.outcome->status);
        if (label && *label) {
          widgets::PillWithCode(label, message.outcome->reason_code.c_str(),
                                outcome_tone(message.outcome->status));
        }
        // "Use Offline" (INV 2.0)
        const bool llm_outage = message.outcome->status == "failed" &&
                                (message.outcome->reason_code == "LLM_UNAVAILABLE" ||
                                 message.outcome->reason_code == "LLM_REJECTED");
        bool has_offline = false;
        if (state_.runtime) {
          for (const auto& profile : state_.runtime->model_profiles) {
            if (profile.provider == "deterministic" || profile.provider == "offline") {
              has_offline = true;
              if (state_.model_profile_id == profile.id) has_offline = false;
            }
          }
        }
        if (llm_outage && has_offline) {
          if (widgets::Button("Use Offline", widgets::ButtonKind::Link)) {
            if (state_.runtime) {
              for (const auto& profile : state_.runtime->model_profiles) {
                if (profile.provider == "deterministic" || profile.provider == "offline") {
                  state_.model_profile_id = profile.id;
                  state_.reasoning_effort.clear();
                  break;
                }
              }
            }
          }
        }
      }
      ImGui::Spacing();
      if (is_assistant) {
        markdown_.draw_text(message.content, ImGui::GetContentRegionAvail().x - dp(48));
      } else {
        ImGui::PushTextWrapPos(ImGui::GetCursorPosX() + ImGui::GetContentRegionAvail().x - dp(48));
        ImGui::TextUnformatted(message.content.c_str());
        ImGui::PopTextWrapPos();
      }

      // Turn diagnostics (INV 2.0 TurnDiagnostics)
      if (state_.activity && state_.activity_session == session_id &&
          state_.activity->turn_id == message.message_id) {
        const auto& activity = *state_.activity;
        ImGui::Spacing();
        widgets::MutedText(approval_phase(activity).c_str());
        widgets::Badge(("Model round " + std::to_string(activity.model_round) +
                        (activity.max_rounds > 0 ? "/" + std::to_string(activity.max_rounds) : ""))
                           .c_str(),
                       colors::code_bg, colors::pill_neutral_text);
        ImGui::SameLine();
        widgets::Badge(("Tools " + std::to_string(activity.tool_calls) +
                        (activity.max_tool_calls > 0 ? "/" + std::to_string(activity.max_tool_calls) : ""))
                           .c_str(),
                       colors::code_bg, colors::pill_neutral_text);
        for (const auto& event : activity.events) {
          ImGui::Text("%s %s", event.tool.c_str(), event.status.c_str());
        }
      }
      ImGui::EndGroup();
      ImGui::EndGroup();
      ImGui::Spacing();
      ImGui::Separator();
      ImGui::PopID();
    }

    // Optimistic pending message
    if (auto* pending = pending_turn(session_id)) {
      ImGui::BeginGroup();
      avatar_circle(colors::avatar_user, "L");
      ImGui::SameLine();
      ImGui::BeginGroup();
      ImGui::TextUnformatted("You");
      ImGui::SameLine();
      widgets::MonoMuted(core::format_h_mm(pending->message.created_at_unix_ms).c_str());
      ImGui::PushTextWrapPos(ImGui::GetCursorPosX() + ImGui::GetContentRegionAvail().x - dp(48));
      ImGui::TextUnformatted(pending->message.content.c_str());
      ImGui::PopTextWrapPos();
      ImGui::EndGroup();
      ImGui::EndGroup();
      ImGui::Separator();
    }

    if (at_bottom) ImGui::SetScrollHereY(1.0f);
    ImGui::EndChild();

    // ---- composer --------------------------------------------------------
    ImGui::Separator();
    if (!state_.error.empty()) widgets::Banner(state_.error.c_str());

    // Guardrail approval panel
    if (auto* pending = pending_turn(session_id);
        pending && pending->has_approval && state_.activity && state_.activity->approval) {
      const auto& approval = *state_.activity->approval;
      if (widgets::BeginCard("##approval", ImVec2(0, 0))) {
        widgets::Heading(3, "Guardrail approval");
        const CapabilityInfo* info = capability_info_for_tool(approval.tool);
        std::string tool_name = info ? info->name : approval.tool;
        ImGui::Text("%s \xC2\xB7 %s", tool_name.c_str(), approval.authority.c_str());
        if (approval.has_input) {
          ImGui::TextUnformatted(approval.input.c_str());
        } else if (approval.has_arguments) {
          widgets::MonoText(approval.arguments.dump(2).c_str());
        }
        if (!pending->approval_error.empty()) widgets::Banner(pending->approval_error.c_str());
        if (widgets::Button("Stop turn", widgets::ButtonKind::Danger)) {
          stop_turn(session_id);
        }
        ImGui::SameLine();
        if (pending->deciding) ImGui::BeginDisabled();
        if (widgets::Button("Deny", widgets::ButtonKind::Quiet)) {
          decide_approval(session_id, pending->approval_turn_id, approval.id, false);
        }
        ImGui::SameLine();
        if (widgets::Button("Approve once", widgets::ButtonKind::Primary)) {
          decide_approval(session_id, pending->approval_turn_id, approval.id, true);
        }
        if (pending->deciding) ImGui::EndDisabled();
      }
      widgets::EndCard();
    }

    const bool turn_running = session_turn_in_progress(session_id);
    const bool composer_disabled =
        state_.busy || turn_running || !state_.service_ready || !state_.runtime.has_value();

    if (composer_disabled) ImGui::BeginDisabled();
    ImGui::BeginChild("##composer-input", ImVec2(0, dp(72)), ImGuiChildFlags_Borders,
                      ImGuiWindowFlags_NoSavedSettings);
    ImGui::InputTextMultiline("##message", &state_.draft, ImVec2(-1.0f, -1.0f),
                              ImGuiInputTextFlags_None);
    ImGui::EndChild();
    if (ImGui::IsItemFocused()) {
      const ImGuiIO& io = ImGui::GetIO();
      if (ImGui::IsKeyPressed(ImGuiKey_Enter, false) && !io.KeyShift) {
        send_message();
      }
    }
    if (composer_disabled) ImGui::EndDisabled();

    // Toolbar
    ImGui::TextUnformatted("Attach tool");
    ImGui::SameLine();
    {
      Attachment* attachment = nullptr;
      if (auto it = state_.attachments.find(session_id); it != state_.attachments.end()) {
        attachment = &it->second;
      }
      const char* current = attachment ? (attachment->view == "spear" ? "Spear: Catalog" : "Arsenal: OCR")
                                       : "Attach";
      ImGui::SetNextItemWidth(dp(140));
      if (ImGui::BeginCombo("##attach-tool", current)) {
        if (ImGui::Selectable("Attach", !attachment)) detach_capability();
        if (ImGui::Selectable("Arsenal: OCR", attachment && attachment->view == "arsenal")) {
          if (!attachment || attachment->view != "arsenal") {
            state_.attachments[session_id] = Attachment{"arsenal", "arsenal_ocr", "scan.png"};
          }
        }
        if (ImGui::Selectable("Spear: Catalog", attachment && attachment->view == "spear")) {
          if (!attachment || attachment->view != "spear") {
            state_.attachments[session_id] = Attachment{"spear", "spear_catalog", "overview"};
          }
        }
        ImGui::EndCombo();
      }
    }

    ImGui::SameLine();
    if (widgets::Button("Choose backend", widgets::ButtonKind::Link)) ImGui::OpenPopup("##backends-pop");
    if (ImGui::BeginPopup("##backends-pop")) {
      if (state_.runtime) {
        for (const auto& profile : state_.runtime->model_profiles) {
          const std::string label = profile_label(profile);
          if (ImGui::Selectable(label.c_str(), state_.model_profile_id == profile.id)) {
            state_.model_profile_id = profile.id;
            apply_runtime_defaults();
          }
        }
      }
      ImGui::EndPopup();
    }

    if (const auto* profile = selected_profile(); profile && !profile->supports_reasoning_effort.empty()) {
      ImGui::SameLine();
      ImGui::SetNextItemWidth(dp(110));
      if (ImGui::BeginCombo("##reasoning", state_.reasoning_effort.empty() ? "Reasoning"
                                                                          : core::capitalize_first(state_.reasoning_effort).c_str())) {
        for (const auto& effort : profile->supports_reasoning_effort) {
          const std::string label = core::capitalize_first(effort);
          if (ImGui::Selectable(label.c_str(), state_.reasoning_effort == effort)) {
            state_.reasoning_effort = effort;
          }
        }
        ImGui::EndCombo();
      }
    }

    ImGui::SameLine();
    ImGui::SetNextItemWidth(dp(130));
    {
      const char* permission_labels[] = {"Manual", "Allow all", "Assisted"};
      const char* permission_values[] = {"manual", "allow_all", "assisted"};
      int current = state_.permission == "manual" ? 0 : (state_.permission == "allow_all" ? 1 : 2);
      if (ImGui::Combo("##permission", &current, permission_labels, 3)) {
        state_.permission = permission_values[current];
      }
    }

    ImGui::SameLine();
    if (turn_running) {
      auto* pending = pending_turn(session_id);
      const char* label = pending && pending->stop_requested ? "Stopping" : "Stop response";
      if (pending && pending->stop_requested) ImGui::BeginDisabled();
      if (widgets::Button(label, widgets::ButtonKind::Stop)) stop_turn(session_id);
      if (pending && pending->stop_requested) ImGui::EndDisabled();
    } else {
      if (composer_disabled) ImGui::BeginDisabled();
      if (widgets::Button("Send message", widgets::ButtonKind::Primary)) send_message();
      if (composer_disabled) ImGui::EndDisabled();
    }

    // Footer
    const bool offline = selected_profile() &&
                         (selected_profile()->provider == "deterministic" ||
                          selected_profile()->provider == "offline");
    widgets::MutedText(offline ? "Offline profile"
                               : "Remote model requests use the configured provider.");
    if (state_.active_session.empty()) ImGui::BeginDisabled();
    if (widgets::Button("IPP_Incidence", widgets::ButtonKind::Link)) {
      state_.incidence_open = true;
      state_.incidence_session = state_.active_session;
      state_.incidence_loaded = false;
      state_.incidence_entries.clear();
    }
    if (state_.active_session.empty()) ImGui::EndDisabled();
  }
  ImGui::EndChild();

  if (has_attachment) {
    ImGui::SameLine(0, dp(16));
    ImGui::BeginChild("##attached-workbench", ImVec2(workbench_w, 0), ImGuiChildFlags_Borders,
                      ImGuiWindowFlags_NoSavedSettings);
    const auto& attachment = state_.attachments[session_id];
    draw_workbench(attachment.view, true);
    ImGui::EndChild();
  }
}

// ---------------------------------------------------------------------------
// Incidence dialog (INV 2.0 IncidenceDialog)
// ---------------------------------------------------------------------------
void Shell::draw_incidence_dialog() {
  bool open = state_.incidence_open;
  if (!open) return;
  if (!widgets::BeginDialog("incidence", "IPP Incidence", &state_.incidence_open, false, 560.0f)) {
    return;
  }
  if (state_.incidence_session.empty()) {
    widgets::MutedText("No session selected");
    widgets::EndDialog();
    return;
  }
  if (!state_.incidence_loaded && !state_.incidence_loading) {
    state_.incidence_loading = true;
    state_.incidence_error.clear();
    const std::string session = state_.incidence_session;
    jobs_.submit<std::vector<api::TurnDiagnosticsEntry>>(
        [this, session](const core::StopToken&) { return api_.turn_diagnostics(session, 100); },
        [this](core::Result<std::vector<api::TurnDiagnosticsEntry>> result) {
          state_.incidence_loading = false;
          state_.incidence_loaded = true;
          if (result.ok()) {
            state_.incidence_entries.clear();
            for (auto& entry : result.value()) {
              if (entry.diagnostics.incidence && entry.diagnostics.incidence->present) {
                state_.incidence_entries.push_back(std::move(entry));
              }
            }
          } else {
            state_.incidence_error = "Could not read the recorded IPP traces.";
          }
        });
  }
  if (!state_.incidence_error.empty()) {
    widgets::Banner(state_.incidence_error.c_str());
  } else if (state_.incidence_loading) {
    widgets::MutedText("Loading IPP traces\xE2\x80\xA6");
  } else if (state_.incidence_entries.empty()) {
    widgets::MutedText(
        "No saved incidence evidence in the recent turn history. Older turns may predate incidence "
        "recording; their identifiers cannot be recovered from chat text.");
  } else {
    int index = 0;
    for (const auto& entry : state_.incidence_entries) {
      const auto& incidence = *entry.diagnostics.incidence;
      ImGui::PushID(entry.message_id.c_str());
      if (ImGui::CollapsingHeader(("Incidence " + std::to_string(index + 1)).c_str(),
                                  index == 0 ? ImGuiTreeNodeFlags_DefaultOpen : 0)) {
        if (incidence.graph.present) {
          widgets::MutedText("Installed graph");
          if (incidence.graph.channels.empty()) {
            widgets::MonoMuted("No installed routes.");
          } else {
            std::string channels = incidence.graph.node + " \xC2\xB7 ";
            for (std::size_t i = 0; i < incidence.graph.channels.size(); ++i) {
              if (i) channels += ", ";
              channels += incidence.graph.channels[i];
            }
            widgets::MonoMuted(channels.c_str());
            for (const auto& route : incidence.graph.routes) {
              widgets::MonoMuted((route.from + " \xE2\x86\x92 " + route.to + " \xC2\xB7 " + route.mode).c_str());
            }
            if (incidence.graph.routes.empty()) widgets::MonoMuted("No installed routes.");
            if (incidence.graph.truncated) widgets::MutedText("Additional graph entries not retained.");
          }
        }
        widgets::MutedText("Observed flow");
        for (const auto& event : incidence.events) {
          if (event.stage != "received") continue;
          std::string line;
          if (!event.from_channel.empty()) line += event.from_channel + " \xE2\x86\x92 ";
          line += event.node + "/" + event.channel;
          if (!event.edge.empty()) line += " \xC2\xB7 " + event.edge;
          widgets::MonoMuted(line.c_str());
        }
        widgets::MutedText("Executor events");
        int n = 1;
        for (const auto& event : incidence.events) {
          widgets::MonoMuted((std::to_string(n++) + ". " + event.channel + " \xC2\xB7 " + event.stage).c_str());
        }
        if (incidence.truncated) widgets::MutedText("Additional events not retained.");
      }
      ImGui::PopID();
      ++index;
    }
  }
  widgets::EndDialog();
}

} // namespace iws::ui::shell
