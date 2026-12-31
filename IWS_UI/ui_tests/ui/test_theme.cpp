#include "imgui.h"
#include "iws_ui/theme/fonts.h"
#include "iws_ui/theme/icons.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"
#include "ui_driver.h"
#include "iws_test.h"

using namespace iws::theme;

IWS_TEST(theme, tokens_match_inv_palette) {
  IWS_CHECK_EQ(colors::ink, IM_COL32(0x20, 0x2d, 0x29, 0xff));
  IWS_CHECK_EQ(colors::muted, IM_COL32(0x74, 0x80, 0x7b, 0xff));
  IWS_CHECK_EQ(colors::line, IM_COL32(0xe1, 0xe8, 0xe2, 0xff));
  IWS_CHECK_EQ(colors::paper, IM_COL32(0xfb, 0xfc, 0xfa, 0xff));
  IWS_CHECK_EQ(colors::page, IM_COL32(0xf4, 0xf7, 0xf4, 0xff));
  IWS_CHECK_EQ(colors::green, IM_COL32(0x17, 0x66, 0x57, 0xff));
  IWS_CHECK_EQ(colors::green_deep, IM_COL32(0x12, 0x4f, 0x44, 0xff));
  IWS_CHECK_EQ(colors::coral, IM_COL32(0xd9, 0x68, 0x53, 0xff));
  IWS_CHECK_EQ(colors::error_bg, IM_COL32(0xff, 0xf2, 0xee, 0xff));
  IWS_CHECK_EQ(colors::error_border, IM_COL32(0xf0, 0xc6, 0xbb, 0xff));
  IWS_CHECK_EQ(colors::error_text, IM_COL32(0x9a, 0x48, 0x38, 0xff));
  IWS_CHECK_EQ(colors::danger, IM_COL32(0x9e, 0x41, 0x35, 0xff));
  IWS_CHECK_EQ(colors::danger_hover, IM_COL32(0x81, 0x37, 0x2b, 0xff));
}

IWS_TEST(theme, apply_maps_tokens_to_style) {
  iws_test::UiDriver driver;
  apply(1.0f);
  const ImGuiStyle& style = ImGui::GetStyle();
  IWS_CHECK_EQ(style.FrameRounding, 6.0f);
  IWS_CHECK_EQ(style.ChildRounding, 8.0f);
  IWS_CHECK_EQ(style.PopupRounding, 8.0f);
  IWS_CHECK_EQ(style.WindowRounding, 8.0f);
  IWS_CHECK_EQ(style.WindowBorderSize, 0.0f);
  IWS_CHECK_EQ(style.FrameBorderSize, 1.0f);
  IWS_CHECK_EQ(style.FramePadding.x, 10.0f);
  IWS_CHECK_EQ(style.FramePadding.y, 6.0f);
  IWS_CHECK_EQ(style.ItemSpacing.x, 8.0f);
  IWS_CHECK_EQ(style.ItemSpacing.y, 8.0f);
  IWS_CHECK_EQ(style.ScrollbarSize, 10.0f);
  IWS_CHECK_EQ(style.Colors[ImGuiCol_WindowBg].x, ImGui::ColorConvertU32ToFloat4(colors::paper).x);
  IWS_CHECK_EQ(style.Colors[ImGuiCol_ModalWindowDimBg].w,
               ImGui::ColorConvertU32ToFloat4(colors::scrim).w);
  IWS_CHECK_EQ(style.Colors[ImGuiCol_Text].x, ImGui::ColorConvertU32ToFloat4(colors::ink).x);
}

IWS_TEST(theme, layout_scale_drives_logical_units_and_fonts) {
  iws_test::UiDriver driver;
  apply(1.0f);
  IWS_CHECK_EQ(dp(10.0f), 10.0f);
  IWS_CHECK_EQ(scale(), 1.0f);
  IWS_CHECK_EQ(ImGui::GetStyle().FontScaleMain, 1.0f);
  IWS_CHECK_EQ(ImGui::GetStyle().FontScaleDpi, 1.0f);
  // The layout scale is applied by dp() and FontScaleMain; the DPI factor stays 1 so the OS
  // content scale is only counted once (IWS_UI/ui_size/UI_SIZE_SCALING.md).
  apply(1.5f);
  IWS_CHECK_EQ(dp(10.0f), 15.0f);
  IWS_CHECK_EQ(scale(), 1.5f);
  IWS_CHECK_EQ(ImGui::GetStyle().FontScaleMain, 1.5f);
  IWS_CHECK_EQ(ImGui::GetStyle().FontScaleDpi, 1.0f);
  apply(1.0f);
}

IWS_TEST(theme, redraw_request_is_consumed_once) {
  request_redraw();
  IWS_CHECK(consume_redraw_request());
  IWS_CHECK(!consume_redraw_request());
}

IWS_TEST(theme, all_icons_draw_without_assert) {
  iws_test::UiDriver driver;
  driver.frames(2, []() {
    ImGui::Begin("icons");
    ImDrawList* dl = ImGui::GetWindowDrawList();
    const Icon kAllIcons[] = {
        Icon::Workflow,    Icon::Archive,    Icon::Chart,        Icon::Book,
        Icon::Folder,      Icon::Message,    Icon::Plus,         Icon::Refresh,
        Icon::Gear,        Icon::More,       Icon::Close,        Icon::ArrowUp,
        Icon::Stop,        Icon::Sparkles,   Icon::Activity,     Icon::Shield,
        Icon::Key,         Icon::Wrench,     Icon::Search,       Icon::ChevronLeft,
        Icon::ChevronRight, Icon::ChevronDown, Icon::Check,      Icon::Play,
        Icon::Edit,        Icon::Trash,      Icon::ExternalLink, Icon::Image,
        Icon::Cube,
    };
    int index = 0;
    for (const Icon icon : kAllIcons) {
      draw_icon(dl, icon, ImVec2(40.0f + static_cast<float>(index) * 24.0f, 40.0f), 16.0f,
                colors::ink);
      ++index;
    }
    ImGui::End();
  });
  IWS_CHECK(true);
}

IWS_TEST(theme, icon_button_is_named_by_tooltip_and_clickable) {
  iws_test::UiDriver driver;
  int clicks = 0;
  const auto draw = [&]() {
    ImGui::Begin("icon-button");
    if (icon_button("##ib", Icon::Gear, "Local profile settings")) ++clicks;
    ImGui::End();
  };
  driver.frames(2, draw);
  IWS_CHECK(driver.exists("Local profile settings"));
  IWS_CHECK(driver.click("Local profile settings", draw));
  IWS_CHECK_EQ(clicks, 1);
}

IWS_TEST(theme, layout_constants_match_inv) {
  IWS_CHECK_EQ(kSidebarWidth, 248.0f);
  IWS_CHECK_EQ(kDetailsWidth, 276.0f);
  IWS_CHECK_EQ(kTopbarHeight, 58.0f);
  IWS_CHECK_EQ(kMinCenterWidth, 420.0f);
  IWS_CHECK_EQ(kLeftBreakpoint, 1120.0f);
  IWS_CHECK_EQ(kStackBreakpoint, 900.0f);
}
