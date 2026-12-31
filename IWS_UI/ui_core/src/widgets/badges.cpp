#include "iws_ui/widgets/badges.h"

#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"

namespace iws::ui::widgets {
namespace {

void pill_tones(PillTone tone, ImU32& bg, ImU32& fg) {
  switch (tone) {
    case PillTone::Ok:
      bg = theme::colors::pill_ok_bg;
      fg = theme::colors::pill_ok_text;
      break;
    case PillTone::Warn:
      bg = theme::colors::pill_warn_bg;
      fg = theme::colors::pill_warn_text;
      break;
    case PillTone::Error:
      bg = theme::colors::pill_err_bg;
      fg = theme::colors::pill_err_text;
      break;
    case PillTone::Neutral:
    default:
      bg = theme::colors::pill_neutral_bg;
      fg = theme::colors::pill_neutral_text;
      break;
  }
}

} // namespace

void Badge(const char* text, ImU32 background, ImU32 foreground) {
  if (!text) return;
  const ImVec2 ts = ImGui::CalcTextSize(text);
  const ImVec2 pad(theme::dp(7), theme::dp(2));
  const ImVec2 pos = ImGui::GetCursorScreenPos();
  const ImVec2 size(ts.x + pad.x * 2, ts.y + pad.y * 2);
  ImDrawList* dl = ImGui::GetWindowDrawList();
  dl->AddRectFilled(pos, pos + size, background, theme::dp(4));
  dl->AddText(pos + pad, foreground, text);
  ImGui::Dummy(size);
}

void Pill(const char* text, PillTone tone) {
  ImU32 bg = 0;
  ImU32 fg = 0;
  pill_tones(tone, bg, fg);
  Badge(text, bg, fg);
}

void PillWithCode(const char* text, const char* code, PillTone tone) {
  ImU32 bg = 0;
  ImU32 fg = 0;
  pill_tones(tone, bg, fg);
  const std::string label = code && *code ? std::string(text ? text : "") + " " + code
                                          : std::string(text ? text : "");
  Badge(label.c_str(), bg, fg);
}

void StatusDot(ImU32 color, bool with_ring) {
  const float r = theme::dp(4);
  const ImVec2 pos = ImGui::GetCursorScreenPos();
  const float ring = with_ring ? theme::dp(3) : 0.0f;
  const float box = (r + ring) * 2;
  ImDrawList* dl = ImGui::GetWindowDrawList();
  const ImVec2 center = pos + ImVec2(box * 0.5f, box * 0.5f);
  if (with_ring) dl->AddCircleFilled(center, r + ring, theme::colors::ready_ring);
  dl->AddCircleFilled(center, r, color);
  ImGui::Dummy(ImVec2(box, box));
}

void StatusLine(bool ready, const char* text) {
  StatusDot(ready ? theme::colors::ready : theme::colors::coral, true);
  ImGui::SameLine();
  ImGui::AlignTextToFramePadding();
  ImGui::PushStyleColor(ImGuiCol_Text, ImGui::ColorConvertU32ToFloat4(theme::colors::muted));
  ImGui::TextUnformatted(text ? text : "");
  ImGui::PopStyleColor();
}

} // namespace iws::ui::widgets
