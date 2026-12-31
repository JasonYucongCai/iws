#include <algorithm>

#include "imgui.h"
#include "imgui_stdlib.h"
#include "iws_ui/core/strings.h"
#include "iws_ui/core/time.h"
#include "iws_ui/theme/icons.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"
#include "iws_ui/widgets/badges.h"
#include "iws_ui/widgets/banner.h"
#include "iws_ui/widgets/buttons.h"
#include "iws_ui/widgets/card.h"
#include "iws_ui/widgets/dialog.h"
#include "iws_ui/widgets/search_field.h"
#include "iws_ui/widgets/switch.h"
#include "iws_ui/widgets/text.h"
#include "shell.h"

namespace iws::ui::shell {
namespace {
using namespace iws::theme;

const char* run_status_label(const std::string& status) {
  if (status == "running") return "Running";
  if (status == "completed") return "Completed";
  if (status == "failed") return "Failed";
  if (status == "cancelled") return "Cancelled";
  return "";
}

ImU32 run_status_color(const std::string& status) {
  if (status == "completed") return colors::pill_ok_text;
  if (status == "failed" || status == "cancelled") return colors::pill_err_text;
  return colors::muted;
}

} // namespace

// ---------------------------------------------------------------------------
// Sessions view (INV 2.1)
// ---------------------------------------------------------------------------
void Shell::draw_sessions() {
  const float pad = dp(24);
  ImGui::Dummy(ImVec2(0, dp(4)));
  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginGroup();
  widgets::Eyebrow("History");
  widgets::Heading(1, "Sessions");
  int visible = 0;
  for (const auto& session : state_.sessions) {
    if (state_.sessions_search.empty() ||
        core::contains_ci(session.title, state_.sessions_search)) {
      ++visible;
    }
  }
  widgets::MutedText((std::to_string(visible) + " sessions").c_str());
  widgets::SearchField("sessions-search", &state_.sessions_search, "Search sessions", dp(320));
  ImGui::EndGroup();

  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginChild("##sessions-list", ImVec2(0, 0), ImGuiChildFlags_None,
                    ImGuiWindowFlags_NoSavedSettings);
  bool any = false;
  for (const auto& session : state_.sessions) {
    if (!state_.sessions_search.empty() && !core::contains_ci(session.title, state_.sessions_search)) {
      continue;
    }
    any = true;
    const std::string name = session.title.empty() ? "New conversation" : session.title;
    ImGui::PushID(session.session_id.c_str());
    theme::draw_icon(ImGui::GetWindowDrawList(), Icon::Message,
                     ImGui::GetCursorScreenPos() + ImVec2(dp(8), dp(8)), dp(16), colors::muted);
    ImGui::Dummy(ImVec2(dp(22), dp(16)));
    ImGui::SameLine();
    if (widgets::Button(name.c_str(), widgets::ButtonKind::Link)) select_session(session.session_id);
    ImGui::SameLine(ImGui::GetWindowWidth() - dp(220));
    if (widgets::Button("Rename", widgets::ButtonKind::Link)) {
      state_.history_dialog.open = true;
      state_.history_dialog.action = 'r';
      state_.history_dialog.is_project = false;
      state_.history_dialog.target_id = session.session_id;
      state_.history_dialog.target_name = name;
      state_.history_dialog.name_input = name;
      state_.history_dialog.error.clear();
      state_.history_dialog.busy = false;
    }
    ImGui::SameLine();
    if (widgets::Button("Move to project", widgets::ButtonKind::Link)) {
      state_.history_dialog.open = true;
      state_.history_dialog.action = 'm';
      state_.history_dialog.is_project = false;
      state_.history_dialog.target_id = session.session_id;
      state_.history_dialog.target_name = name;
      state_.history_dialog.name_input.clear();
      state_.history_dialog.error.clear();
    }
    ImGui::SameLine();
    if (widgets::Button("Delete", widgets::ButtonKind::Link)) {
      state_.history_dialog.open = true;
      state_.history_dialog.action = 'd';
      state_.history_dialog.is_project = false;
      state_.history_dialog.target_id = session.session_id;
      state_.history_dialog.target_name = name;
      state_.history_dialog.error.clear();
    }
    ImGui::PopID();
  }
  if (!any) widgets::MutedText(state_.sessions_search.empty() ? "No sessions yet."
                                                              : "No matching sessions.");
  ImGui::EndChild();
}

// ---------------------------------------------------------------------------
// Projects view (INV 2.1)
// ---------------------------------------------------------------------------
void Shell::draw_projects() {
  const float pad = dp(24);
  ImGui::Dummy(ImVec2(0, dp(4)));
  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginGroup();
  widgets::Eyebrow("History");
  widgets::Heading(1, "Projects");
  if (widgets::Button("+ New project", widgets::ButtonKind::Quiet)) {
    state_.history_dialog.open = true;
    state_.history_dialog.action = 'c';
    state_.history_dialog.is_project = true;
    state_.history_dialog.target_id.clear();
    state_.history_dialog.target_name.clear();
    state_.history_dialog.name_input.clear();
    state_.history_dialog.error.clear();
  }
  ImGui::EndGroup();

  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginChild("##projects-list", ImVec2(0, 0), ImGuiChildFlags_None,
                    ImGuiWindowFlags_NoSavedSettings);
  if (state_.projects.empty()) widgets::MutedText("No projects yet.");
  for (const auto& project : state_.projects) {
    ImGui::PushID(project.project_id.c_str());
    const bool selected = project.project_id == state_.selected_project;
    theme::draw_icon(ImGui::GetWindowDrawList(), Icon::Folder,
                     ImGui::GetCursorScreenPos() + ImVec2(dp(8), dp(8)), dp(16),
                     selected ? colors::green : colors::muted);
    ImGui::Dummy(ImVec2(dp(22), dp(16)));
    ImGui::SameLine();
    if (widgets::Button(project.name.c_str(),
                        selected ? widgets::ButtonKind::Primary : widgets::ButtonKind::Link)) {
      if (selected) {
        state_.selected_project.clear();
        state_.project_sessions.clear();
      } else {
        state_.selected_project = project.project_id;
        state_.project_sessions_loading = true;
        const std::string pid = project.project_id;
        jobs_.submit<std::vector<api::SessionSummary>>(
            [this, pid](const core::StopToken&) { return api_.project_sessions(pid); },
            [this](core::Result<std::vector<api::SessionSummary>> result) {
              state_.project_sessions_loading = false;
              if (result.ok()) state_.project_sessions = result.value();
              else state_.project_sessions_error = result.error().message;
            });
      }
    }
    ImGui::SameLine();
    if (widgets::Button("Rename", widgets::ButtonKind::Link)) {
      state_.history_dialog.open = true;
      state_.history_dialog.action = 'r';
      state_.history_dialog.is_project = true;
      state_.history_dialog.target_id = project.project_id;
      state_.history_dialog.target_name = project.name;
      state_.history_dialog.name_input = project.name;
      state_.history_dialog.error.clear();
    }
    ImGui::SameLine();
    if (widgets::Button("Delete", widgets::ButtonKind::Link)) {
      state_.history_dialog.open = true;
      state_.history_dialog.action = 'd';
      state_.history_dialog.is_project = true;
      state_.history_dialog.target_id = project.project_id;
      state_.history_dialog.target_name = project.name;
      state_.history_dialog.error.clear();
    }
    ImGui::PopID();
  }

  if (!state_.selected_project.empty()) {
    ImGui::Spacing();
    ImGui::Separator();
    for (const auto& project : state_.projects) {
      if (project.project_id == state_.selected_project) {
        widgets::Heading(2, project.name.c_str());
        break;
      }
    }
    if (state_.project_sessions_loading) {
      widgets::MutedText("Loading sessions\xE2\x80\xA6");
    } else if (!state_.project_sessions_error.empty()) {
      widgets::Banner(state_.project_sessions_error.c_str());
    } else if (state_.project_sessions.empty()) {
      widgets::MutedText("No sessions in this project.");
    }
    for (const auto& session : state_.project_sessions) {
      const std::string name = session.title.empty() ? "New conversation" : session.title;
      if (widgets::Button(name.c_str(), widgets::ButtonKind::Link)) select_session(session.session_id);
    }
  }
  ImGui::EndChild();
}

// ---------------------------------------------------------------------------
// Automations view (INV 2.2)
// ---------------------------------------------------------------------------
void Shell::draw_automations() {
  auto& automations = state_.automations;
  const float pad = dp(24);
  ImGui::Dummy(ImVec2(0, dp(4)));
  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginGroup();
  widgets::Eyebrow("Agent workspace");
  widgets::Heading(1, "Automations");
  ImGui::SameLine();
  if (theme::icon_button("##refresh-automations", Icon::Refresh, "Refresh automations")) {
    state_.error.clear();
    automations.loaded = false;
    load_automations();
  }
  const bool new_disabled = state_.busy || !automations.loaded || automations.folders.empty();
  if (new_disabled) ImGui::BeginDisabled();
  if (widgets::Button("+ New automation", widgets::ButtonKind::Primary)) {
    automations.editor_open = true;
    automations.editing_id.clear();
    automations.editor = api::AutomationInput{};
    automations.editor.trigger = "manual";
    automations.editor.enabled = true;
    automations.editor.schedule_time = "09:00";
    automations.editor_error.clear();
    automations.editor_autofocus = true;
  }
  if (new_disabled) ImGui::EndDisabled();
  widgets::MutedText("Daily triggers use local time and run while IWS is serving.");
  ImGui::EndGroup();

  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginChild("##automations-list", ImVec2(0, 0), ImGuiChildFlags_None,
                    ImGuiWindowFlags_NoSavedSettings);
  if (!automations.loaded) {
    widgets::MutedText("Loading automations\xE2\x80\xA6");
  } else if (automations.items.empty()) {
    widgets::MutedText("No saved automations.");
  }
  for (auto& automation : automations.items) {
    ImGui::PushID(automation.id.c_str());
    if (widgets::BeginCard(("##automation-" + automation.id).c_str(), ImVec2(0, 0))) {
      theme::draw_icon(ImGui::GetWindowDrawList(), Icon::Workflow,
                       ImGui::GetCursorScreenPos() + ImVec2(dp(8), dp(8)), dp(16), colors::green);
      ImGui::Dummy(ImVec2(dp(20), dp(16)));
      ImGui::SameLine();
      widgets::Heading(3, automation.name.c_str());
      ImGui::SameLine();
      widgets::MonoMuted(automation.folder_path.empty() ? "." : automation.folder_path.c_str());

      std::string subline;
      if (automation.trigger == "daily") subline += "Daily at " + automation.schedule_time + " \xC2\xB7 ";
      else subline += "Manual \xC2\xB7 ";
      subline += automation.has_channel_id && !automation.channel_id.empty() ? automation.channel_id
                                                                             : "Default agent";
      subline += " \xC2\xB7 ";
      subline += automation.has_model_profile_id && !automation.model_profile_id.empty()
                     ? automation.model_profile_id
                     : "Default model";
      widgets::MutedText(subline.c_str());

      bool enabled = automation.enabled;
      if (widgets::Switch(("Enable " + automation.name).c_str(), &enabled)) {
        api::AutomationInput input = automation;
        input.enabled = enabled;
        const std::string id = automation.id;
        jobs_.submit<api::Automation>(
            [this, input, id](const core::StopToken&) { return api_.save_automation(input, id); },
            [this](core::Result<api::Automation> result) {
              if (!result.ok()) set_error(result.error().message);
              load_automations();
            });
      }
      ImGui::SameLine();
      const bool latest_running = !automation.run_history.empty() &&
                                  automation.run_history.front().status == "running";
      if (state_.busy || !automations.starting_id.empty() || latest_running) ImGui::BeginDisabled();
      if (widgets::Button(("Run " + automation.name).c_str(), widgets::ButtonKind::Quiet)) {
        run_automation(automation.id);
      }
      if (state_.busy || !automations.starting_id.empty() || latest_running) ImGui::EndDisabled();
      ImGui::SameLine();
      if (widgets::Button(("Edit " + automation.name).c_str(), widgets::ButtonKind::Quiet)) {
        automations.editor_open = true;
        automations.editing_id = automation.id;
        automations.editor = automation;
        automations.editor_error.clear();
        automations.editor_autofocus = true;
      }
      ImGui::SameLine();
      if (widgets::Button(("Delete " + automation.name).c_str(), widgets::ButtonKind::Link)) {
        automations.delete_open = true;
        automations.delete_id = automation.id;
        automations.delete_name = automation.name;
      }

      if (!automation.run_history.empty()) {
        const std::string latest = automation.run_history.front().status;
        const std::string header =
            "Run history \xC2\xB7 " + std::to_string(automation.run_history.size());
        if (ImGui::CollapsingHeader(header.c_str())) {
          widgets::MutedText(("Latest: " + std::string(run_status_label(latest))).c_str());
          for (const auto& run : automation.run_history) {
            ImGui::PushStyleColor(ImGuiCol_Text,
                                  ImGui::ColorConvertU32ToFloat4(run_status_color(run.status)));
            ImGui::TextUnformatted(run_status_label(run.status));
            ImGui::PopStyleColor();
            ImGui::SameLine();
            widgets::MutedText(core::format_date_time(run.started_at_unix_ms).c_str());
            if (!run.summary.empty() && run.summary != run_status_label(run.status)) {
              widgets::MutedText(run.summary.c_str());
            }
            if (!run.session_id.empty()) {
              ImGui::SameLine();
              if (widgets::Button(("Open chat ##" + run.id).c_str(), widgets::ButtonKind::Link)) {
                select_session(run.session_id);
              }
            }
          }
          if (automation.run_history.empty()) widgets::MutedText("No runs recorded.");
        }
      }
      if (!automations.starting_id.empty() && automations.starting_id == automation.id) {
        widgets::MutedText(("Starting " + automation.name + "\xE2\x80\xA6").c_str());
      }
    }
    widgets::EndCard();
    ImGui::PopID();
  }
  ImGui::EndChild();
}

// ---------------------------------------------------------------------------
// Automation editor dialog (INV 2.2)
// ---------------------------------------------------------------------------
void Shell::draw_automation_editor() {
  auto& automations = state_.automations;
  if (automations.editor_open) {
    const char* title = automations.editing_id.empty() ? "New automation" : "Edit automation";
    if (widgets::BeginDialog("automation-editor", title, &automations.editor_open, false, 560.0f)) {
      auto& ed = automations.editor;
      if (ed.name.empty() && automations.editor_autofocus) ImGui::SetKeyboardFocusHere();
      ImGui::TextUnformatted("Name");
      ImGui::SetNextItemWidth(-1.0f);
      ImGui::InputText("##name", &ed.name);
      automations.editor_autofocus = false;

      ImGui::TextUnformatted("Trigger");
      if (ImGui::RadioButton("Manual", ed.trigger == "manual")) ed.trigger = "manual";
      ImGui::SameLine();
      if (ImGui::RadioButton("Daily", ed.trigger == "daily")) ed.trigger = "daily";
      if (ed.trigger == "daily") {
        ImGui::TextUnformatted("Run at local time");
        ImGui::SetNextItemWidth(dp(100));
        ImGui::InputText("##time", &ed.schedule_time);
      } else {
        widgets::MutedText("Run on demand");
      }

      ImGui::TextUnformatted("Working folder");
      ImGui::SetNextItemWidth(-1.0f);
      const char* folder_label = ed.folder_path.empty() ? "Workspace root" : ed.folder_path.c_str();
      if (ImGui::BeginCombo("##folder", folder_label)) {
        if (ImGui::Selectable("Workspace root", ed.folder_path.empty())) {
          ed.folder_path.clear();
          ed.has_folder_path = false;
        }
        for (const auto& folder : automations.folders) {
          if (ImGui::Selectable(folder.c_str(), ed.folder_path == folder)) {
            ed.folder_path = folder;
            ed.has_folder_path = true;
          }
        }
        ImGui::EndCombo();
      }
      widgets::MutedText(
          "Folder is task context; actual file access remains controlled by deployment workspace "
          "permissions.");

      ImGui::TextUnformatted("Instructions");
      ImGui::InputTextMultiline("##prompt", &ed.prompt, ImVec2(-1.0f, dp(90)));

      ImGui::TextUnformatted("Mode");
      auto mode_card = [&](const char* title_text, const char* detail, const char* value) {
        if (ImGui::RadioButton(title_text, ed.mode == value)) ed.mode = value;
        ImGui::SameLine();
        widgets::MutedText(detail);
      };
      mode_card("Interactive", "Step-by-step, with tool approvals", "interactive");
      mode_card("Plan", "Plan only; no tool calls", "plan");
      mode_card("Autopilot", "Complete the task end to end", "autopilot");

      ImGui::TextUnformatted("Tool permissions");
      auto permission_card = [&](const char* title_text, const char* detail, const char* value) {
        if (ImGui::RadioButton(title_text, ed.permission_mode == value)) ed.permission_mode = value;
        ImGui::SameLine();
        widgets::MutedText(detail);
      };
      permission_card("Always ask", "Approve every tool call", "manual");
      permission_card("Assisted", "Auto-allow read-only tools", "assisted");
      permission_card("Approve all", "Run without browser prompts", "allow_all");

      if (ed.trigger == "daily") {
        widgets::MutedText(
            "Daily runs are local. They require Autopilot with Approve all; deployment permissions "
            "still apply.");
        if (!(ed.mode == "autopilot" && ed.permission_mode == "allow_all")) {
          widgets::Banner(
              "Daily schedules require Autopilot and Approve all so they can run without an "
              "interactive approval dialog.");
        }
      }
      widgets::Switch("Enabled", &ed.enabled);

      if (!automations.editor_error.empty()) widgets::Banner(automations.editor_error.c_str());

      const bool invalid_daily = ed.trigger == "daily" &&
                                 !(ed.mode == "autopilot" && ed.permission_mode == "allow_all");
      if (widgets::Button("Cancel", widgets::ButtonKind::Quiet)) automations.editor_open = false;
      ImGui::SameLine();
      if (invalid_daily) ImGui::BeginDisabled();
      if (widgets::Button("Save automation", widgets::ButtonKind::Primary)) save_automation_editor();
      if (invalid_daily) ImGui::EndDisabled();
    }
    widgets::EndDialog();
  }

  if (automations.delete_open) {
    if (widgets::BeginDialog("automation-delete", "Delete automation", &automations.delete_open, false, 460.0f)) {
      const std::string text =
          "Delete " + automations.delete_name +
          "? Run history will be deleted with it; completed chats stay in its Project.";
      ImGui::PushTextWrapPos(0.0f);
      ImGui::TextUnformatted(text.c_str());
      ImGui::PopTextWrapPos();
      if (widgets::Button("Cancel", widgets::ButtonKind::Quiet)) automations.delete_open = false;
      ImGui::SameLine();
      if (widgets::Button("Delete", widgets::ButtonKind::Danger)) {
        const std::string id = automations.delete_id;
        automations.delete_open = false;
        jobs_.submit<void>(
            [this, id](const core::StopToken&) { return api_.delete_automation(id); },
            [this](core::Result<void> result) {
              if (!result.ok()) set_error(result.error().message);
              load_automations();
            });
      }
    }
    widgets::EndDialog();
  }
}

// ---------------------------------------------------------------------------
// History dialogs (INV 2.1 action dialogs + WorkspaceDialog)
// ---------------------------------------------------------------------------
void Shell::draw_history_dialogs() {
  auto& dlg = state_.history_dialog;
  if (!dlg.open) return;
  const char* title = "Rename conversation";
  if (dlg.action == 'c') title = "New project";
  else if (dlg.action == 'r') title = dlg.is_project ? "Rename project" : "Rename conversation";
  else if (dlg.action == 'm') title = "Move conversation";
  else if (dlg.action == 'd') title = dlg.is_project ? "Delete project" : "Delete conversation";

  if (!widgets::BeginDialog("history-dialog", title, &dlg.open, dlg.busy, 460.0f)) return;

  if (dlg.action == 'r' || dlg.action == 'c') {
    ImGui::TextUnformatted("Name");
    ImGui::SetNextItemWidth(-1.0f);
    ImGui::InputText("##name", &dlg.name_input);
  } else if (dlg.action == 'm') {
    ImGui::TextUnformatted("Project");
    ImGui::SetNextItemWidth(-1.0f);
    const char* label = "No project";
    for (const auto& project : state_.projects) {
      if (project.project_id == dlg.name_input) label = project.name.c_str();
    }
    if (ImGui::BeginCombo("##move-project", label)) {
      if (ImGui::Selectable("No project", dlg.name_input.empty())) dlg.name_input.clear();
      for (const auto& project : state_.projects) {
        if (ImGui::Selectable(project.name.c_str(), dlg.name_input == project.project_id)) {
          dlg.name_input = project.project_id;
        }
      }
      ImGui::EndCombo();
    }
  } else if (dlg.action == 'd') {
    const std::string text = "Delete " + dlg.target_name + "?";
    widgets::Heading(3, text.c_str());
    widgets::MutedText(dlg.is_project
                           ? "Its conversations will stay in Sessions."
                           : "This permanently removes the conversation and its messages.");
  }

  if (!dlg.error.empty()) widgets::Banner(dlg.error.c_str());

  if (widgets::Button("Cancel", widgets::ButtonKind::Quiet) && !dlg.busy) dlg.open = false;
  ImGui::SameLine();
  const char* confirm = dlg.action == 'd' ? "Delete"
                       : dlg.action == 'm' ? "Move"
                                           : "Save";
  const bool save_disabled = (dlg.action == 'r' || dlg.action == 'c') &&
                             core::trim(dlg.name_input).empty();
  if (dlg.busy || save_disabled) ImGui::BeginDisabled();
  const auto kind = dlg.action == 'd' ? widgets::ButtonKind::Danger : widgets::ButtonKind::Primary;
  if (widgets::Button(confirm, kind)) apply_history_dialog();
  if (dlg.busy || save_disabled) ImGui::EndDisabled();

  widgets::EndDialog();
}

} // namespace iws::ui::shell
