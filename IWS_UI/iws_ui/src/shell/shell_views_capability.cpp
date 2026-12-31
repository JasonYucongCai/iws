#include <algorithm>

#include "capability_info.h"
#include "imgui.h"
#include "imgui_stdlib.h"
#include "iws_ui/arsenal/arsenal_registry.h"
#include "iws_ui/core/strings.h"
#include "iws_ui/markdown/markdown_view.h"
#include "iws_ui/theme/icons.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"
#include "iws_ui/widgets/badges.h"
#include "iws_ui/widgets/banner.h"
#include "iws_ui/widgets/buttons.h"
#include "iws_ui/widgets/card.h"
#include "iws_ui/widgets/dialog.h"
#include "iws_ui/widgets/progress.h"
#include "iws_ui/widgets/search_field.h"
#include "iws_ui/widgets/switch.h"
#include "iws_ui/widgets/text.h"
#include "shell.h"

namespace iws::ui::shell {
namespace {
using namespace iws::theme;

const api::Capability* find_capability(const std::vector<api::Capability>& caps, const std::string& id) {
  for (const auto& cap : caps) {
    if (cap.id == id) return &cap;
  }
  return nullptr;
}

std::string initial_input_for(const std::string& view) {
  if (view == "spear") return "overview";
  if (view == "arsenal") return "";
  if (view == "news_monitor") return "status";
  return "";
}

} // namespace

// ---------------------------------------------------------------------------
// Arsenal / Spear capability lists (INV 2.3)
// ---------------------------------------------------------------------------
void Shell::draw_capability() {
  const float pad = dp(24);
  const bool is_arsenal = state_.view == "arsenal";
  const CapabilityInfo* primary = capability_info_for(is_arsenal ? "arsenal" : "spear");
  if (!state_.capability.loaded) {
    widgets::LoadingBar(-1.0f, dp(300));
    widgets::MutedText("Loading capabilities\xE2\x80\xA6");
    return;
  }

  // Full-page Arsenal subview with a native module or the workbench.
  if (is_arsenal && !state_.arsenal_subview.empty()) {
    ImGui::Dummy(ImVec2(0, dp(4)));
    ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
    if (widgets::Button("Back to IPP capabilities", widgets::ButtonKind::Quiet)) {
      state_.arsenal_subview.clear();
    }
    ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
    ImGui::BeginChild("##arsenal-subview", ImVec2(0, 0), ImGuiChildFlags_None,
                      ImGuiWindowFlags_NoSavedSettings);
    const std::string module_id = state_.arsenal_subview;
    if (find_arsenal(module_id) != nullptr) {
      draw_arsenal_module(module_id);
    } else {
      draw_workbench(module_id, false);
    }
    ImGui::EndChild();
    return;
  }

  ImGui::Dummy(ImVec2(0, dp(4)));
  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginGroup();
  widgets::Eyebrow("IPP capabilities");
  widgets::Heading(1, is_arsenal ? "Arsenal" : "Spear");
  if (primary) widgets::MutedText(primary->detail);
  ImGui::EndGroup();

  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginChild("##capability-list", ImVec2(0, 0), ImGuiChildFlags_None,
                    ImGuiWindowFlags_NoSavedSettings);

  for (const auto& info : kCapabilityInfo) {
    const bool spear_entry = std::string_view(info.view) == "spear";
    if (is_arsenal == spear_entry) continue;
    if (!is_arsenal && !spear_entry) continue;
    const api::Capability* cap = find_capability(state_.capability.capabilities, info.tool_id);
    ImGui::PushID(info.view);
    if (widgets::BeginCard(("##cap-" + std::string(info.view)).c_str(), ImVec2(0, 0))) {
      widgets::Heading(3, info.name);
      widgets::MonoMuted(info.folder);
      widgets::MutedText(info.detail);
      bool enabled = cap && cap->enabled;
      const bool available = cap && cap->available;
      widgets::SwitchOpts opts;
      opts.disabled = !available;
      opts.state_text = !available ? "Unavailable" : nullptr;
      if (widgets::Switch((std::string("Enable ") + info.name).c_str(), &enabled, opts)) {
        const std::string id = info.tool_id;
        jobs_.submit<std::vector<api::Capability>>(
            [this, id, enabled](const core::StopToken&) { return api_.set_capability(id, enabled); },
            [this](core::Result<std::vector<api::Capability>> result) {
              if (result.ok()) state_.capability.capabilities = result.value();
              else set_error(result.error().message);
            });
      }
      ImGui::SameLine();
      if (widgets::Button((std::string("Open ") + info.name).c_str(), widgets::ButtonKind::Primary)) {
        state_.capability.workbench_view = info.view;
        state_.capability.workbench_input = initial_input_for(info.view);
        state_.capability.workbench_has_result = false;
        state_.capability.workbench_result.clear();
        state_.capability.workbench_markdown.clear();
        state_.capability.workbench_error.clear();
        if (is_arsenal && std::string_view(info.view) != "spear" && find_arsenal(info.view) != nullptr) {
          state_.arsenal_subview = info.view;
        }
      }
      if (!is_arsenal && state_.capability.workbench_view == info.view) {
        ImGui::Separator();
        draw_workbench(info.view, false);
      }
    }
    widgets::EndCard();
    ImGui::PopID();
  }

  if (is_arsenal) {
    // Skill record (INV 2.3)
    const api::Capability* skill = find_capability(state_.capability.capabilities, "arsenal_skill");
    if (widgets::BeginCard("##skill", ImVec2(0, 0))) {
      widgets::Heading(3, "Skill");
      widgets::MonoMuted("IWS_Aresenal/skill_arsenal");
      bool enabled = skill && skill->enabled;
      if (widgets::Switch("Enable Skill", &enabled)) {
        jobs_.submit<std::vector<api::Capability>>(
            [this, enabled](const core::StopToken&) { return api_.set_capability("arsenal_skill", enabled); },
            [this](core::Result<std::vector<api::Capability>> result) {
              if (result.ok()) state_.capability.capabilities = result.value();
              else set_error(result.error().message);
            });
      }
      ImGui::SameLine();
      widgets::MutedText("Draft names use [a-z0-9-]{1,48}; Markdown sources up to 12 KB.");
    }
    widgets::EndCard();

    // Inventory folders not bound to a known capability
    for (const auto& item : state_.capability.inventory) {
      if (!item.capability.empty()) continue;
      ImGui::PushID(item.folder.c_str());
      widgets::MonoText(item.folder.c_str());
      ImGui::SameLine();
      widgets::MutedText(!item.available ? "Unbound" : (item.enabled ? "On" : "Off"));
      ImGui::PopID();
    }
  }
  ImGui::EndChild();
}

// ---------------------------------------------------------------------------
// Generic capability workbench (INV 2.4)
// ---------------------------------------------------------------------------
void Shell::draw_workbench(const std::string& view_key, bool attached) {
  const CapabilityInfo* info = capability_info_for(view_key.c_str());
  if (!info) {
    widgets::MutedText("Unknown capability.");
    return;
  }
  auto& capability = state_.capability;
  widgets::Heading(2, info->name);
  if (attached) {
    ImGui::SameLine();
    if (widgets::Button((std::string("Detach ") + info->title).c_str(), widgets::ButtonKind::Link)) {
      detach_capability();
      return;
    }
  } else if (!attached) {
    ImGui::SameLine();
    if (widgets::Button("Open with agent", widgets::ButtonKind::Link)) {
      attach_capability(view_key);
      return;
    }
  }
  widgets::MutedText(info->detail);
  ImGui::Spacing();

  const std::string view = view_key;
  if (view == "arsenal") {
    ImGui::TextUnformatted("OCR inbox filename");
    ImGui::SetNextItemWidth(-1.0f);
    ImGui::InputTextWithHint("##ocr-input", "scan.png", &capability.workbench_input);
    if (widgets::Button(capability.workbench_running ? "Running\xE2\x80\xA6" : "Extract text",
                        widgets::ButtonKind::Primary)) {
      run_capability(view_key);
    }
  } else if (view == "spear") {
    ImGui::TextUnformatted("Source catalog");
    static const char* kOptions[] = {
        "overview", "usa", "china", "global", "realtime", "fetch:bls_cpi_2024",
        "fetch:qcew_ca_2024_q1", "fetch:owid_life_expectancy"};
    const char* current = capability.workbench_input.empty() ? "overview"
                                                             : capability.workbench_input.c_str();
    ImGui::SetNextItemWidth(-1.0f);
    if (ImGui::BeginCombo("##spear-select", current)) {
      for (const char* option : kOptions) {
        if (ImGui::Selectable(option, capability.workbench_input == option)) {
          capability.workbench_input = option;
        }
      }
      ImGui::EndCombo();
    }
    const bool is_fetch = core::starts_with(capability.workbench_input, "fetch:");
    if (widgets::Button(capability.workbench_running ? "Running\xE2\x80\xA6"
                                                     : (is_fetch ? "Fetch public sample" : "View catalog"),
                        widgets::ButtonKind::Primary)) {
      run_capability(view_key);
    }
  } else if (view == "news_monitor") {
    ImGui::TextUnformatted("Operation");
    static const char* kLabels[] = {"Service status", "Configured sources", "Fetch once"};
    static const char* kValues[] = {"status", "sources", "fetch"};
    int current = 0;
    for (int i = 0; i < 3; ++i) {
      if (capability.workbench_input == kValues[i]) current = i;
    }
    ImGui::SetNextItemWidth(-1.0f);
    if (ImGui::Combo("##news-op", &current, kLabels, 3)) capability.workbench_input = kValues[current];
    if (widgets::Button(capability.workbench_running ? "Running\xE2\x80\xA6"
                                                     : (current == 0   ? "Read status"
                                                        : current == 1 ? "List sources"
                                                                       : "Fetch once"),
                        widgets::ButtonKind::Primary)) {
      run_capability(view_key);
    }
  } else if (view == "knowledge_graph") {
    ImGui::TextUnformatted("Operation");
    static const char* kLabels[] = {"Search corpus", "View graph"};
    static const char* kValues[] = {"search", "view"};
    int current = 0;
    for (int i = 0; i < 2; ++i) {
      if (capability.workbench_input == kValues[i]) current = i;
    }
    ImGui::SetNextItemWidth(-1.0f);
    if (ImGui::Combo("##kg-op", &current, kLabels, 2)) capability.workbench_input = kValues[current];
    ImGui::TextUnformatted(current == 0 ? "Search terms" : "SI ID or title");
    ImGui::SetNextItemWidth(-1.0f);
    ImGui::InputText("##kg-input", &capability.workbench_input);
    if (widgets::Button(capability.workbench_running ? "Running\xE2\x80\xA6"
                                                     : (current == 0 ? "Search corpus" : "Open graph"),
                        widgets::ButtonKind::Primary)) {
      run_capability(view_key);
    }
  } else if (view == "recursive_improvement") {
    ImGui::TextUnformatted("Candidate review request");
    ImGui::InputTextMultiline("##ri-input", &capability.workbench_input, ImVec2(-1.0f, dp(80)));
  } else if (view == "medical_image" || view == "multi_agent_construct") {
    ImGui::TextUnformatted(view == "medical_image" ? "OpenMedical analysis JSON"
                                                   : "IPP declaration or workflow JSON");
    ImGui::InputTextMultiline("##json-input", &capability.workbench_input, ImVec2(-1.0f, dp(100)));
  }

  if (attached) {
    ImGui::Spacing();
    if (widgets::Button("Ask agent", widgets::ButtonKind::Quiet)) {
      state_.draft = "Use the " + std::string(info->name) + " tool with this input: " +
                     capability.workbench_input;
      state_.view = "chat";
    }
  }

  ImGui::Spacing();
  if (!capability.workbench_error.empty()) widgets::Banner(capability.workbench_error.c_str());
  if (capability.workbench_has_result) {
    if (!capability.workbench_review.empty()) widgets::Heading(3, capability.workbench_review.c_str());
    if (!capability.workbench_markdown.empty()) {
      markdown_.draw_text(capability.workbench_markdown, ImGui::GetContentRegionAvail().x);
    } else if (!capability.workbench_result.empty()) {
      ImGui::PushStyleColor(ImGuiCol_ChildBg, ImGui::ColorConvertU32ToFloat4(colors::pre_bg));
      ImGui::BeginChild("##result", ImVec2(0, dp(180)), ImGuiChildFlags_Borders);
      ImGui::PushFont(fonts_.mono, theme::kMonoSize);
      ImGui::TextUnformatted(capability.workbench_result.c_str());
      ImGui::PopFont();
      ImGui::EndChild();
      ImGui::PopStyleColor();
    }
  }

  if (attached && state_.activity && state_.activity_session == state_.active_session) {
    ImGui::Separator();
    widgets::Heading(3, "Agent activity");
    const auto& activity = *state_.activity;
    if (activity.approval && activity.approval->tool == info->tool_id) {
      widgets::MutedText("Awaiting approval");
    } else if (activity.active && !activity.events.empty()) {
      widgets::MutedText("Waiting for tool calls");
    } else {
      widgets::MutedText("No tool activity");
    }
    for (const auto& event : activity.events) {
      if (event.tool != info->tool_id) continue;
      ImGui::Text("%s %s", event.input.empty() ? event.tool.c_str() : event.input.c_str(),
                  event.status.c_str());
      if (!event.result.empty()) widgets::MutedText(event.result.c_str());
    }
  }
}

// ---------------------------------------------------------------------------
// Native arsenal module host (TECH 11.6)
// ---------------------------------------------------------------------------
ArsenalContext Shell::make_arsenal_context() {
  return ArsenalContext{jobs_, settings_, timers_, fonts_, &api_, options_.repo_root,
                        [this](std::string_view) {}, []() { theme::request_redraw(); }};
}

ArsenalModule* Shell::arsenal_module_for(const std::string& id) {
  auto it = arsenal_modules_.find(id);
  if (it != arsenal_modules_.end()) return it->second.get();
  const ArsenalRegistration* reg = find_arsenal(id);
  if (!reg || !reg->factory) return nullptr;
  auto module = reg->factory();
  if (!module) return nullptr;
  ArsenalContext ctx = make_arsenal_context();
  module->on_attach(ctx);
  ArsenalModule* raw = module.get();
  arsenal_modules_[id] = std::move(module);
  return raw;
}

void Shell::draw_arsenal_module(const std::string& id) {
  ArsenalModule* module = arsenal_module_for(id);
  if (!module) {
    widgets::Banner("This arsenal module is not registered.", widgets::BannerKind::Info);
    return;
  }
  active_arsenal_module_ = id;
  const ImVec2 avail = ImGui::GetContentRegionAvail();
  module->draw(avail);
}

// ---------------------------------------------------------------------------
// SI workbench (INV 2.6)
// ---------------------------------------------------------------------------
void Shell::draw_si() {
  auto& si = state_.si;
  const float pad = dp(24);
  ImGui::Dummy(ImVec2(0, dp(4)));
  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginGroup();
  widgets::Eyebrow("Scientific Infrastructure \xC2\xB7 SL V4.0.0");
  widgets::Heading(1, "IWS_SI");
  if (widgets::Switch("Enable IWS_SI for agents", &si.enabled)) {
    const bool enabled = si.enabled;
    jobs_.submit<std::vector<api::Capability>>(
        [this, enabled](const core::StopToken&) { return api_.set_capability("iws_si", enabled); },
        [this](core::Result<std::vector<api::Capability>>) {});
  }
  widgets::MutedText(si.enabled ? "Agent access on"
                                : (si.available ? "Agent access off" : "Router unavailable"));
  ImGui::SameLine();
  if (theme::icon_button("##refresh-si", Icon::Refresh, "Refresh SI catalog")) {
    si.loaded = false;
    load_si_catalog();
  }
  ImGui::EndGroup();

  ImGui::SetCursorPosX(ImGui::GetCursorPosX() + pad);
  ImGui::BeginChild("##si-body", ImVec2(0, 0), ImGuiChildFlags_None,
                    ImGuiWindowFlags_NoSavedSettings);
  if (!si.loaded) {
    widgets::LoadingBar(-1.0f, dp(260));
    widgets::MutedText("Loading SI catalog\xE2\x80\xA6");
  } else if (!si.error.empty()) {
    widgets::Banner(si.error.c_str());
  } else {
    widgets::MutedText((std::to_string(si.databases.size()) + " readable corpora").c_str());
    ImGui::SameLine();
    widgets::MutedText((std::to_string(si.utilities.size()) + " read-only utilities").c_str());
    if (!si.protocol.empty()) {
      ImGui::SameLine();
      widgets::MonoMuted(si.protocol.c_str());
    }

    const char* tabs[] = {"Corpora", "SI Construct", "Utilities"};
    for (int t = 0; t < 3; ++t) {
      if (ImGui::RadioButton(tabs[t], si.tab == t)) si.tab = t;
      ImGui::SameLine();
    }
    ImGui::Dummy(ImVec2(0, 4));

    if (si.tab == 2) {
      for (const auto& util : si.utilities) {
        theme::draw_icon(ImGui::GetWindowDrawList(), Icon::Wrench,
                         ImGui::GetCursorScreenPos() + ImVec2(dp(8), dp(8)), dp(16), colors::green);
        ImGui::Dummy(ImVec2(dp(20), dp(16)));
        ImGui::SameLine();
        ImGui::TextUnformatted(util.name.c_str());
        ImGui::SameLine();
        std::string ops;
        for (const auto& op : util.operations) {
          if (!ops.empty()) ops += " \xC2\xB7 ";
          ops += core::capitalize_first(op);
        }
        widgets::MutedText(ops.c_str());
        ImGui::SameLine();
        widgets::Pill("Read only", widgets::PillTone::Neutral);
      }
      widgets::MutedText("Corpus writing and conversion remain operator-managed.");
    } else {
      const float left_w = std::max(dp(230), ImGui::GetContentRegionAvail().x * 0.36f);
      ImGui::BeginChild("##si-left", ImVec2(left_w, 0), ImGuiChildFlags_None,
                        ImGuiWindowFlags_NoSavedSettings);
      widgets::SearchField("si-filter", &si.filter, "Filter corpora");
      for (const auto& db : si.databases) {
        if (db.constructed != (si.tab == 1)) continue;
        if (!si.filter.empty() && !core::contains_ci(db.title, si.filter) &&
            !core::contains_ci(db.database_key, si.filter)) {
          continue;
        }
        const bool selected = db.database_key == si.selected_key;
        if (widgets::Button(db.title.c_str(),
                            selected ? widgets::ButtonKind::Primary : widgets::ButtonKind::Quiet)) {
          si.selected_key = db.database_key;
          si.reader.open = false;
          si.has_hits = false;
        }
        widgets::MonoMuted(db.database_key.c_str());
        if (db.document_count >= 0) {
          widgets::MutedText((std::to_string(db.document_count) + " documents").c_str());
        }
      }
      if (si.databases.empty()) {
        widgets::MutedText(si.tab == 1 ? "No constructed corpora found." : "No constructed corpora found.");
      }
      ImGui::EndChild();

      ImGui::SameLine();
      ImGui::BeginChild("##si-right", ImVec2(0, 0), ImGuiChildFlags_None,
                        ImGuiWindowFlags_NoSavedSettings);
      if (si.selected_key.empty()) {
        widgets::MutedText("Select a corpus to open its SI utilities.");
      } else {
        const char* ops[] = {"Search", "Read", "Inspect", "Verify"};
        for (int t = 0; t < 4; ++t) {
          if (ImGui::RadioButton(ops[t], si.operation == t)) si.operation = t;
          ImGui::SameLine();
        }
        ImGui::Dummy(ImVec2(0, 4));
        if (si.operation == 0) {
          ImGui::TextUnformatted("Search terms");
          ImGui::SetNextItemWidth(-1.0f);
          ImGui::InputText("##si-search", &si.search_terms);
        } else if (si.operation == 1) {
          ImGui::TextUnformatted("SI document ID");
          ImGui::SetNextItemWidth(-1.0f);
          ImGui::InputText("##si-doc", &si.document_id);
          if (widgets::Button(si.document_id.empty() ? "Open index" : "Open document",
                              widgets::ButtonKind::Quiet)) {
            run_si_operation();
          }
        } else if (si.operation == 2) {
          widgets::MutedText("Read corpus metadata from the selected database.");
        } else {
          widgets::MutedText(
              "Verify against SI v4.0.0: schema, SQLite integrity, full-text index, SI_IDs, "
              "classification, local maps, and facsimiles.");
        }
        const char* submit[] = {"Search corpus", "Open document", "Inspect corpus", "Verify corpus"};
        if (si.running) ImGui::BeginDisabled();
        if (widgets::Button(si.running ? "Running..." : submit[si.operation],
                            widgets::ButtonKind::Primary)) {
          run_si_operation();
        }
        if (si.running) ImGui::EndDisabled();

        if (si.has_hits) {
          if (si.hits.empty()) widgets::MutedText("No matching documents.");
          for (const auto& hit : si.hits) {
            if (widgets::Button(hit.title.c_str(), widgets::ButtonKind::Link)) {
              open_si_document(hit.si_id);
            }
            widgets::MutedText(hit.excerpt.c_str());
          }
        } else if (!si.result_text.empty() && !si.reader.open) {
          widgets::MutedText("Utility result");
          ImGui::TextUnformatted(si.result_text.c_str());
        }
        if (si.reader.open) {
          ImGui::Separator();
          if (!si.reader.previous_id.empty() &&
              widgets::Button("\xE2\x80\xB9 Previous", widgets::ButtonKind::Quiet)) {
            open_si_document(si.reader.previous_id);
          }
          ImGui::SameLine();
          if (!si.reader.next_id.empty() &&
              widgets::Button("Next \xE2\x80\xBA", widgets::ButtonKind::Quiet)) {
            open_si_document(si.reader.next_id);
          }
          widgets::Heading(2, si.reader.title.c_str());
          markdown_.draw_text(si.reader.markdown, ImGui::GetContentRegionAvail().x);
          if (!si.reader.links.empty()) {
            if (ImGui::CollapsingHeader(
                    ("Linked documents (" + std::to_string(si.reader.links.size()) + ")").c_str())) {
              for (const auto& link : si.reader.links) {
                if (widgets::Button((link.label + " ##" + link.href).c_str(), widgets::ButtonKind::Link)) {
                  open_si_document(link.target_id);
                }
                widgets::MutedText(link.direction == "outgoing" ? "Outgoing" : "Incoming");
              }
            }
          }
        }
      }
      ImGui::EndChild();
    }
  }
  ImGui::EndChild();
}

// ---------------------------------------------------------------------------
// Backend dialog (INV 2.5)
// ---------------------------------------------------------------------------
void Shell::draw_backend_dialog() {
  if (!widgets::BeginDialog("local-profile-settings", "Local profile settings", &state_.settings_open,
                            state_.backend.editor_open, 620.0f)) {
    return;
  }
  auto& backend = state_.backend;
  if (ImGui::RadioButton("Guardrails", backend.tab == 0)) backend.tab = 0;
  ImGui::SameLine();
  if (ImGui::RadioButton("LLM backends", backend.tab == 1)) backend.tab = 1;
  ImGui::Separator();

  if (backend.tab == 0) {
    if (!backend.loaded_guardrails) {
      widgets::MutedText("Loading guardrails...");
      load_guardrails();
    } else {
      int tool_calls = static_cast<int>(backend.guardrails.max_tool_calls);
      int rounds = static_cast<int>(backend.guardrails.max_rounds);
      ImGui::TextUnformatted("Maximum tool calls per chat turn");
      ImGui::SetNextItemWidth(-1.0f);
      ImGui::InputInt("##guardrid", &tool_calls);
      ImGui::TextUnformatted("Maximum model rounds (think/act steps) per chat turn");
      ImGui::SetNextItemWidth(-1.0f);
      ImGui::InputInt("##maxr", &rounds);
      if (widgets::Button("Save guardrails", widgets::ButtonKind::Primary)) {
        api::Guardrails next;
        next.max_tool_calls = std::clamp(tool_calls, 1, 128);
        next.max_rounds = std::clamp(rounds, 1, 200);
        jobs_.submit<api::Guardrails>(
            [this, next](const core::StopToken&) { return api_.save_guardrails(next); },
            [this](core::Result<api::Guardrails> result) {
              if (result.ok()) {
                state_.backend.guardrails = result.value();
                state_.backend.guardrails_status = "Saved";
              } else {
                state_.backend.guardrails_status = result.error().message;
              }
            });
      }
      if (!backend.guardrails_status.empty()) {
        ImGui::SameLine();
        widgets::MutedText(backend.guardrails_status.c_str());
      }
    }
  } else {
    if (!backend.loaded_backends) {
      widgets::MutedText("Loading backends...");
      load_backends();
    }
    ImGui::TextUnformatted("LLM backends");
    ImGui::SameLine();
    if (widgets::Button("+ Add backend", widgets::ButtonKind::Quiet)) {
      backend.editor_open = true;
      backend.editing_id.clear();
      backend.spec = api::BackendSpec{};
      backend.spec.provider = "deepseek";
      backend.spec.api_type = "chat_completions";
      backend.spec.max_input_tokens = 131072;
      backend.spec.max_output_tokens = 4096;
      backend.spec.tool_calling = true;
      backend.api_key.clear();
      backend.name.clear();
      backend.editor_error.clear();
    }
    if (backend.backends.empty()) widgets::MutedText("No managed backends.");
    for (const auto& managed : backend.backends) {
      ImGui::PushID(managed.id.c_str());
      theme::draw_icon(ImGui::GetWindowDrawList(), Icon::Key,
                       ImGui::GetCursorScreenPos() + ImVec2(dp(8), dp(8)), dp(16), colors::muted);
      ImGui::Dummy(ImVec2(dp(20), dp(16)));
      ImGui::SameLine();
      const std::string label = !managed.backend.model_name.empty() ? managed.backend.model_name
                                                                    : managed.backend.model;
      ImGui::TextUnformatted(label.c_str());
      widgets::MutedText((managed.backend.provider + " \xC2\xB7 " + managed.backend.model + " \xC2\xB7 " +
                          (managed.key_configured ? "Key configured" : "No API key"))
                             .c_str());
      if (widgets::Button((std::string("Edit ") + managed.backend.model).c_str(),
                          widgets::ButtonKind::Quiet)) {
        backend.editing_id = managed.id;
        backend.spec = managed.backend;
        backend.api_key.clear();
        backend.name = managed.name;
        backend.editor_error.clear();
        backend.editor_open = true;
      }
      ImGui::SameLine();
      if (widgets::Button((std::string("Remove ") + managed.backend.model).c_str(),
                          widgets::ButtonKind::Link)) {
        backend.remove_open = true;
        backend.remove_id = managed.id;
        backend.remove_model = managed.backend.model;
      }
      ImGui::PopID();
      ImGui::Separator();
    }
    if (backend.remove_open) {
      ImGui::Text("Remove %s and its stored API key?", backend.remove_model.c_str());
      if (widgets::Button("Cancel", widgets::ButtonKind::Quiet)) backend.remove_open = false;
      ImGui::SameLine();
      if (widgets::Button("Remove", widgets::ButtonKind::Danger)) {
        const std::string id = backend.remove_id;
        backend.remove_open = false;
        jobs_.submit<void>(
            [this, id](const core::StopToken&) { return api_.delete_backend(id); },
            [this](core::Result<void> result) {
              if (!result.ok()) set_error(result.error().message);
              load_backends();
            });
      }
    }
  }

  // Editor as a nested dialog while settings stay open.
  if (backend.editor_open && widgets::BeginDialog(
                                 "llm-backend-editor",
                                 backend.editing_id.empty() ? "New LLM backend" : "Edit LLM backend",
                                 &backend.editor_open, false, 560.0f)) {
    static const char* kProviders[] = {"deepseek", "openai", "anthropic", "grok", "custom", "copilot", "offline"};
    static const char* kProviderLabels[] = {"DeepSeek", "OpenAI", "Anthropic", "Grok", "Custom endpoint",
                                            "Copilot", "Offline"};
    int current = 0;
    for (int i = 0; i < 7; ++i) {
      if (backend.spec.provider == kProviders[i]) current = i;
    }
    ImGui::TextUnformatted("Provider");
    ImGui::SetNextItemWidth(-1.0f);
    if (ImGui::Combo("##provider", &current, kProviderLabels, 7)) {
      backend.spec.provider = kProviders[current];
      backend.spec_touched = true;
      if (backend.spec.provider == "deepseek") backend.spec.endpoint = "https://api.deepseek.com";
      else if (backend.spec.provider == "openai") backend.spec.endpoint = "https://api.openai.com/v1";
      else if (backend.spec.provider == "anthropic") backend.spec.endpoint = "https://api.anthropic.com/v1";
      else if (backend.spec.provider == "grok") backend.spec.endpoint = "https://api.x.ai/v1";
      else backend.spec.endpoint.reset();
      if (backend.spec.provider == "offline") {
        backend.spec.tool_calling = false;
        backend.spec.vision = false;
        backend.spec.thinking = false;
      }
    }
    ImGui::TextUnformatted("Model ID");
    ImGui::SetNextItemWidth(-1.0f);
    ImGui::InputText("##model", &backend.spec.model);
    ImGui::TextUnformatted("Model name");
    ImGui::SetNextItemWidth(-1.0f);
    ImGui::InputText("##modelname", &backend.spec.model_name);
    std::string endpoint = backend.spec.endpoint ? *backend.spec.endpoint : "";
    ImGui::TextUnformatted("API URL");
    ImGui::SetNextItemWidth(-1.0f);
    if (ImGui::InputText("##endpoint", &endpoint)) {
      backend.spec.endpoint = endpoint;
      backend.spec_touched = true;
    }
    const bool key_required = backend.editing_id.empty() || backend.spec_touched;
    ImGui::TextUnformatted(backend.editing_id.empty() ? "API key" : "Replace API key");
    ImGui::SetNextItemWidth(-1.0f);
    ImGui::InputTextWithHint("##apikey", "Leave blank to keep the stored key", &backend.api_key,
                             ImGuiInputTextFlags_Password);
    widgets::Switch("Tool calling", &backend.spec.tool_calling);
    widgets::Switch("Vision", &backend.spec.vision);
    widgets::Switch("Thinking", &backend.spec.thinking);
    if (!backend.editor_error.empty()) widgets::Banner(backend.editor_error.c_str());
    if (widgets::Button("Cancel", widgets::ButtonKind::Quiet)) backend.editor_open = false;
    ImGui::SameLine();
    if (key_required && backend.api_key.empty()) ImGui::BeginDisabled();
    if (widgets::Button("Save backend", widgets::ButtonKind::Primary)) save_backend_editor();
    if (key_required && backend.api_key.empty()) ImGui::EndDisabled();
    widgets::EndDialog();
  }
  widgets::EndDialog();
}

} // namespace iws::ui::shell
