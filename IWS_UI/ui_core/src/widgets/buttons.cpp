#include "iws_ui/widgets/buttons.h"

#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"
#include "iws_ui/widgets/probe.h"

namespace iws::ui::widgets {
namespace {

ImVec4 col(ImU32 u) { return ImGui::ColorConvertU32ToFloat4(u); }

} // namespace

bool Button(const char* label, ButtonKind kind, ImVec2 size) {
  if (!label) return false;
  ImGui::PushStyleVar(ImGuiStyleVar_FramePadding, ImVec2(theme::dp(12), theme::dp(7)));
  switch (kind) {
    case ButtonKind::Primary:
      ImGui::PushStyleColor(ImGuiCol_Button, col(theme::colors::green));
      ImGui::PushStyleColor(ImGuiCol_ButtonHovered, col(theme::colors::green_deep));
      ImGui::PushStyleColor(ImGuiCol_ButtonActive, col(theme::colors::green_deep));
      ImGui::PushStyleColor(ImGuiCol_Text, ImVec4(1, 1, 1, 1));
      ImGui::PushStyleColor(ImGuiCol_Border, col(theme::colors::green));
      break;
    case ButtonKind::Danger:
      ImGui::PushStyleColor(ImGuiCol_Button, col(theme::colors::danger));
      ImGui::PushStyleColor(ImGuiCol_ButtonHovered, col(theme::colors::danger_hover));
      ImGui::PushStyleColor(ImGuiCol_ButtonActive, col(theme::colors::danger_hover));
      ImGui::PushStyleColor(ImGuiCol_Text, ImVec4(1, 1, 1, 1));
      ImGui::PushStyleColor(ImGuiCol_Border, col(theme::colors::danger));
      break;
    case ButtonKind::Stop:
      ImGui::PushStyleColor(ImGuiCol_Button, col(theme::colors::stop));
      ImGui::PushStyleColor(ImGuiCol_ButtonHovered, col(theme::colors::stop_hover));
      ImGui::PushStyleColor(ImGuiCol_ButtonActive, col(theme::colors::stop_hover));
      ImGui::PushStyleColor(ImGuiCol_Text, ImVec4(1, 1, 1, 1));
      ImGui::PushStyleColor(ImGuiCol_Border, col(theme::colors::stop));
      break;
    case ButtonKind::Link:
      ImGui::PushStyleColor(ImGuiCol_Button, ImVec4(0, 0, 0, 0));
      ImGui::PushStyleColor(ImGuiCol_ButtonHovered, ImVec4(0, 0, 0, 0));
      ImGui::PushStyleColor(ImGuiCol_ButtonActive, ImVec4(0, 0, 0, 0));
      ImGui::PushStyleColor(ImGuiCol_Text, col(theme::colors::green_deep));
      ImGui::PushStyleColor(ImGuiCol_Border, ImVec4(0, 0, 0, 0));
      break;
    case ButtonKind::Quiet:
    default:
      ImGui::PushStyleColor(ImGuiCol_Button, col(theme::colors::paper));
      ImGui::PushStyleColor(ImGuiCol_ButtonHovered, col(theme::colors::nav_hover));
      ImGui::PushStyleColor(ImGuiCol_ButtonActive, col(theme::colors::nav_active));
      ImGui::PushStyleColor(ImGuiCol_Text, col(theme::colors::ink));
      ImGui::PushStyleColor(ImGuiCol_Border, col(theme::colors::line));
      break;
  }
  const bool clicked = ImGui::Button(label, size);
  const ImVec2 min = ImGui::GetItemRectMin();
  const ImVec2 max = ImGui::GetItemRectMax();
  IWS_PROBE(label, ImVec4(min.x, min.y, max.x - min.x, max.y - min.y), "button");
  ImGui::PopStyleColor(5);
  ImGui::PopStyleVar();
  return clicked;
}

} // namespace iws::ui::widgets
