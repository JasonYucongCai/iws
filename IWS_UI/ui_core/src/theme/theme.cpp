#include "iws_ui/theme/theme.h"

#include <atomic>

#include "iws_ui/theme/tokens.h"

namespace iws::theme {
namespace {
float g_scale = 1.0f;
std::atomic<bool> g_redraw{false};
} // namespace

void request_redraw() { g_redraw.store(true); }

bool consume_redraw_request() { return g_redraw.exchange(false); }

float scale() { return g_scale; }
float dp(float value) { return value * g_scale; }

void apply(float layout_scale) {
  // ImGui coordinates are logical points: the backend multiplies by the framebuffer scale when it
  // renders. `layout_scale` already includes the display resolution/DPI part from ui_size, so it
  // is applied directly to dp() and as the ImGui font scale (FontScaleMain) exactly once.
  g_scale = layout_scale > 0.05f ? layout_scale : 1.0f;

  ImGuiStyle& style = ImGui::GetStyle();
  style = ImGuiStyle();
  style.ScaleAllSizes(1.0f);
  style.FontSizeBase = 13.0f;
  style.FontScaleMain = g_scale;
  style.FontScaleDpi = 1.0f;

  style.WindowPadding = ImVec2(dp(16), dp(16));
  style.FramePadding = ImVec2(dp(10), dp(6));
  style.CellPadding = ImVec2(dp(8), dp(6));
  style.ItemSpacing = ImVec2(dp(8), dp(8));
  style.ItemInnerSpacing = ImVec2(dp(6), dp(6));
  style.ScrollbarSize = dp(10);
  style.GrabMinSize = dp(10);

  style.WindowRounding = dp(8);
  style.ChildRounding = dp(8);
  style.PopupRounding = dp(8);
  style.FrameRounding = dp(6);
  style.GrabRounding = dp(6);
  style.TabRounding = dp(6);
  style.ScrollbarRounding = dp(8);

  style.WindowBorderSize = 0.0f;
  style.ChildBorderSize = dp(1);
  style.FrameBorderSize = dp(1);
  style.PopupBorderSize = dp(1);

  ImVec4* c = style.Colors;
  auto col = [](ImU32 u) { return ImGui::ColorConvertU32ToFloat4(u); };
  c[ImGuiCol_Text] = col(colors::ink);
  c[ImGuiCol_TextDisabled] = col(colors::muted);
  c[ImGuiCol_WindowBg] = col(colors::paper);
  c[ImGuiCol_ChildBg] = ImVec4(0, 0, 0, 0);
  c[ImGuiCol_PopupBg] = col(colors::paper);
  c[ImGuiCol_Border] = col(colors::line);
  c[ImGuiCol_BorderShadow] = ImVec4(0, 0, 0, 0);
  c[ImGuiCol_FrameBg] = col(colors::paper);
  c[ImGuiCol_FrameBgHovered] = col(colors::nav_hover);
  c[ImGuiCol_FrameBgActive] = col(colors::nav_active);
  c[ImGuiCol_TitleBg] = col(colors::paper);
  c[ImGuiCol_TitleBgActive] = col(colors::paper);
  c[ImGuiCol_TitleBgCollapsed] = col(colors::paper);
  c[ImGuiCol_MenuBarBg] = col(colors::paper);
  c[ImGuiCol_ScrollbarBg] = ImVec4(0, 0, 0, 0);
  c[ImGuiCol_ScrollbarGrab] = col(IM_COL32(0xc9, 0xd4, 0xcc, 0xff));
  c[ImGuiCol_ScrollbarGrabHovered] = col(IM_COL32(0xb3, 0xc4, 0xb8, 0xff));
  c[ImGuiCol_ScrollbarGrabActive] = col(IM_COL32(0x9b, 0xb0, 0xa1, 0xff));
  c[ImGuiCol_CheckMark] = col(colors::green);
  c[ImGuiCol_SliderGrab] = col(colors::green);
  c[ImGuiCol_SliderGrabActive] = col(colors::green_deep);
  c[ImGuiCol_Button] = col(colors::paper);
  c[ImGuiCol_ButtonHovered] = col(colors::nav_hover);
  c[ImGuiCol_ButtonActive] = col(colors::nav_active);
  c[ImGuiCol_Header] = col(colors::nav_active);
  c[ImGuiCol_HeaderHovered] = col(colors::nav_hover);
  c[ImGuiCol_HeaderActive] = col(colors::nav_active);
  c[ImGuiCol_Separator] = col(colors::line);
  c[ImGuiCol_SeparatorHovered] = col(colors::focus);
  c[ImGuiCol_SeparatorActive] = col(colors::green);
  c[ImGuiCol_ResizeGrip] = ImVec4(0, 0, 0, 0);
  c[ImGuiCol_ResizeGripHovered] = col(colors::focus);
  c[ImGuiCol_ResizeGripActive] = col(colors::green);
  c[ImGuiCol_Tab] = col(colors::paper);
  c[ImGuiCol_TabHovered] = col(colors::nav_hover);
  c[ImGuiCol_TabSelected] = col(colors::nav_active);
  c[ImGuiCol_TabSelectedOverline] = col(colors::green);
  c[ImGuiCol_TabDimmed] = col(colors::paper);
  c[ImGuiCol_TabDimmedSelected] = col(colors::nav_active);
  c[ImGuiCol_PlotLines] = col(colors::green);
  c[ImGuiCol_PlotLinesHovered] = col(colors::green_deep);
  c[ImGuiCol_PlotHistogram] = col(colors::green);
  c[ImGuiCol_PlotHistogramHovered] = col(colors::green_deep);
  c[ImGuiCol_TableHeaderBg] = col(colors::code_bg);
  c[ImGuiCol_TableBorderStrong] = col(colors::line);
  c[ImGuiCol_TableBorderLight] = col(colors::line);
  c[ImGuiCol_TableRowBg] = ImVec4(0, 0, 0, 0);
  c[ImGuiCol_TableRowBgAlt] = ImVec4(0, 0, 0, 0);
  c[ImGuiCol_TextSelectedBg] = col(IM_COL32(0x8c, 0xce, 0xab, 0x59));
  c[ImGuiCol_DragDropTarget] = col(colors::focus);
  c[ImGuiCol_NavCursor] = col(colors::focus);
  c[ImGuiCol_ModalWindowDimBg] = col(colors::scrim);
  c[ImGuiCol_NavWindowingHighlight] = col(colors::focus);
  c[ImGuiCol_NavWindowingDimBg] = col(colors::scrim);
}

} // namespace iws::theme
