#include <cmath>

#include "imgui.h"
#include "imgui_stdlib.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"
#include "iws_ui/widgets/probe.h"
#include "iws_ui/widgets/progress.h"
#include "iws_ui/widgets/search_field.h"
#include "iws_ui/widgets/switch.h"

namespace iws::ui::widgets {

bool Switch(const char* label, bool* value, SwitchOpts opts) {
  if (!value) return false;
  ImGui::PushID(label ? label : "switch");
  if (opts.disabled) ImGui::BeginDisabled();

  const float track_w = theme::dp(34);
  const float track_h = theme::dp(20);
  const float knob = theme::dp(14);
  if (label && *label && opts.label_before) {
    ImGui::AlignTextToFramePadding();
    ImGui::TextUnformatted(label);
    ImGui::SameLine();
  }
  const ImVec2 pos = ImGui::GetCursorScreenPos();
  const bool clicked = ImGui::InvisibleButton("##sw", ImVec2(track_w, track_h));
  const bool hovered = ImGui::IsItemHovered();
  const ImVec2 min = ImGui::GetItemRectMin();
  const ImVec2 max = ImGui::GetItemRectMax();
  IWS_PROBE(label ? label : "switch", ImVec4(min.x, min.y, max.x - min.x, max.y - min.y), "switch");

  ImDrawList* dl = ImGui::GetWindowDrawList();
  const ImU32 track = *value ? theme::colors::switch_track_on : theme::colors::switch_track_off;
  dl->AddRectFilled(pos, pos + ImVec2(track_w, track_h), track, track_h * 0.5f);
  const float knob_x = *value ? pos.x + track_w - knob - theme::dp(3) : pos.x + theme::dp(3);
  dl->AddCircleFilled(ImVec2(knob_x + knob * 0.5f, pos.y + track_h * 0.5f), knob * 0.5f,
                      theme::colors::switch_knob);
  if (hovered && !opts.disabled) {
    dl->AddRect(pos, pos + ImVec2(track_w, track_h), theme::colors::focus, track_h * 0.5f,
                theme::dp(2));
  }

  bool changed = false;
  if (clicked && !opts.disabled) {
    *value = !*value;
    changed = true;
  }
  if (label && *label && !opts.label_before) {
    ImGui::SameLine();
    ImGui::AlignTextToFramePadding();
    ImGui::TextUnformatted(label);
  }
  if (opts.state_text && *opts.state_text) {
    ImGui::SameLine();
    ImGui::PushStyleColor(ImGuiCol_Text, ImGui::ColorConvertU32ToFloat4(theme::colors::muted));
    ImGui::TextUnformatted(opts.state_text);
    ImGui::PopStyleColor();
  }
  if (opts.disabled) ImGui::EndDisabled();
  ImGui::PopID();
  return changed;
}

bool SearchField(const char* id, std::string* text, const char* hint, float width) {
  if (!text) return false;
  ImGui::PushID(id ? id : "search");
  ImGui::SetNextItemWidth(width > 0 ? width : -1.0f);
  const bool changed = ImGui::InputTextWithHint("##search", hint ? hint : "Search", text,
                                                ImGuiInputTextFlags_None);
  const ImVec2 min = ImGui::GetItemRectMin();
  const ImVec2 max = ImGui::GetItemRectMax();
  IWS_PROBE(hint ? hint : (id ? id : "search"), ImVec4(min.x, min.y, max.x - min.x, max.y - min.y),
            "input");
  ImGui::PopID();
  return changed;
}

void Spinner(const char* label) {
  const ImVec2 pos = ImGui::GetCursorScreenPos();
  const float radius = theme::dp(7);
  ImDrawList* dl = ImGui::GetWindowDrawList();
  const float t = static_cast<float>(ImGui::GetTime());
  const float start = t * 4.0f;
  dl->PathArcTo(pos + ImVec2(radius + theme::dp(2), radius + theme::dp(2)), radius, start,
                start + 3.6f, 16);
  dl->PathStroke(theme::colors::green, theme::dp(2));
  ImGui::Dummy(ImVec2(radius * 2 + theme::dp(6), radius * 2 + theme::dp(6)));
  if (label && *label) {
    ImGui::SameLine();
    ImGui::AlignTextToFramePadding();
    ImGui::TextUnformatted(label);
  }
  theme::request_redraw();
}

void LoadingBar(float t, float width) {
  const float w = width > 0 ? width : ImGui::GetContentRegionAvail().x;
  const float h = theme::dp(3);
  const ImVec2 pos = ImGui::GetCursorScreenPos();
  ImDrawList* dl = ImGui::GetWindowDrawList();
  dl->AddRectFilled(pos, pos + ImVec2(w, h), theme::colors::line, h * 0.5f);
  float progress = t;
  if (progress < 0.0f) {
    progress = std::fmod(static_cast<float>(ImGui::GetTime()) * 0.7f, 1.0f);
    theme::request_redraw();
  }
  const float sweep = w * 0.28f;
  const float x0 = pos.x + (w - sweep) * progress;
  dl->AddRectFilled(ImVec2(x0, pos.y), ImVec2(x0 + sweep, pos.y + h), theme::colors::green,
                    h * 0.5f);
  ImGui::Dummy(ImVec2(w, h));
}

} // namespace iws::ui::widgets
