#include <cfloat>
#include <string>

#include "iws_ui/core/log.h"
#include "iws_ui/theme/icons.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"
#include "iws_ui/widgets/banner.h"
#include "iws_ui/widgets/card.h"
#include "iws_ui/widgets/dialog.h"
#include "iws_ui/widgets/probe.h"
#include "iws_ui/widgets/text.h"

namespace iws::ui::widgets {

void Banner(const char* text, BannerKind kind) {
  if (!text || !*text) return;
  IWS_LOG_WARN("banner: %s", text);
  const ImVec2 pos = ImGui::GetCursorScreenPos();
  const float width = ImGui::GetContentRegionAvail().x;
  const ImVec2 ts = ImGui::CalcTextSize(text, nullptr, false, width - theme::dp(24));
  const ImVec2 pad(theme::dp(12), theme::dp(8));
  const ImVec2 size(width, ts.y + pad.y * 2);
  ImDrawList* dl = ImGui::GetWindowDrawList();
  const ImU32 bg = kind == BannerKind::Error ? theme::colors::error_bg : theme::colors::mint;
  const ImU32 border = kind == BannerKind::Error ? theme::colors::error_border : theme::colors::line;
  const ImU32 fg = kind == BannerKind::Error ? theme::colors::error_text : theme::colors::green_deep;
  dl->AddRectFilled(pos, pos + size, bg, theme::dp(8));
  dl->AddRect(pos, pos + size, border, theme::dp(8));
  dl->AddText(ImGui::GetFont(), ImGui::GetFontSize(), pos + pad, fg, text, nullptr, width - pad.x * 2);
  ImGui::Dummy(size);
  IWS_PROBE(text, ImVec4(pos.x, pos.y, size.x, size.y), "alert");
}

bool BeginCard(const char* id, ImVec2 size) {
  ImGui::PushStyleVar(ImGuiStyleVar_ChildRounding, theme::dp(8));
  ImGui::PushStyleVar(ImGuiStyleVar_ChildBorderSize, theme::dp(1));
  ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(theme::dp(12), theme::dp(12)));
  ImGui::PushStyleColor(ImGuiCol_ChildBg, ImGui::ColorConvertU32ToFloat4(theme::colors::paper));
  ImGui::PushStyleColor(ImGuiCol_Border, ImGui::ColorConvertU32ToFloat4(theme::colors::line));
  // size.y == 0 means "auto height" (a zero-height child would otherwise take all remaining space).
  const ImGuiChildFlags child_flags =
      ImGuiChildFlags_Borders | (size.y <= 0.0f ? ImGuiChildFlags_AutoResizeY : ImGuiChildFlags_None);
  return ImGui::BeginChild(id, size, child_flags, ImGuiWindowFlags_NoSavedSettings);
}

void EndCard() {
  ImGui::EndChild();
  ImGui::PopStyleColor(2);
  ImGui::PopStyleVar(3);
}

bool BeginDialog(const char* id, const char* title, bool* open, bool busy, float width) {
  if (!open || !*open) return false;
  if (!ImGui::IsPopupOpen(id, ImGuiPopupFlags_AnyPopupId | ImGuiPopupFlags_AnyPopupLevel)) {
    ImGui::OpenPopup(id);
  }
  const ImVec2 center = ImGui::GetMainViewport()->GetCenter();
  ImGui::SetNextWindowPos(center, ImGuiCond_Appearing, ImVec2(0.5f, 0.5f));
  ImGui::SetNextWindowSizeConstraints(ImVec2(theme::dp(280), 0), ImVec2(theme::dp(width), FLT_MAX));
  const ImGuiWindowFlags flags = ImGuiWindowFlags_NoTitleBar | ImGuiWindowFlags_NoResize |
                                 ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoSavedSettings |
                                 ImGuiWindowFlags_NoScrollbar;
  bool keep_open = true;
  ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(theme::dp(18), theme::dp(16)));
  ImGui::PushStyleVar(ImGuiStyleVar_WindowRounding, theme::dp(12));
  if (!ImGui::BeginPopupModal(id, &keep_open, flags)) {
    ImGui::PopStyleVar(2);
    if (!keep_open) *open = false;
    return false;
  }

  bool request_close = false;
  Heading(2, title ? title : "");
  ImGui::SameLine();
  ImGui::SetCursorPosX(ImGui::GetWindowWidth() - ImGui::GetStyle().WindowPadding.x - theme::dp(32));
  ImGui::BeginDisabled(busy);
  if (theme::icon_button("##dialog-close", theme::Icon::Close, "Close")) request_close = true;
  ImGui::EndDisabled();
  ImGui::Separator();
  if (!busy && ImGui::IsKeyPressed(ImGuiKey_Escape, false)) request_close = true;
  if (request_close) {
    keep_open = false;
  }
  if (!keep_open) {
    ImGui::CloseCurrentPopup();
    *open = false;
    ImGui::EndPopup();
    ImGui::PopStyleVar(2);
    return false;
  }
  return true;
}

void EndDialog() {
  ImGui::EndPopup();
  ImGui::PopStyleVar(2);
}

} // namespace iws::ui::widgets
