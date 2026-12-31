#pragma once
#include "imgui.h"

namespace iws::theme {

// Applies the IWS design tokens to ImGuiStyle (TECH 9.1). Resets the style.
// `layout_scale` is the combined scale from IWS_UI/ui_size (display resolution, DPI, window size
// and user zoom); it multiplies every logical size via dp() and is the ImGui font scale
// (style.FontScaleMain). See IWS_UI/ui_size/UI_SIZE_SCALING.md.
void apply(float layout_scale);
// Active layout scale (1.0 = design size, 1.5 = 150 %, ...).
float scale();
// Logical design px -> ImGui points for the active layout scale.
float dp(float value);

// Event-driven redraw request (TECH 6.2). Functions are thread-safe.
void request_redraw();
bool consume_redraw_request();

// Unit suffixes / helpers
constexpr float kSidebarWidth = 248.0f;
constexpr float kDetailsWidth = 276.0f;
constexpr float kTopbarHeight = 58.0f;
constexpr float kMinCenterWidth = 420.0f;
constexpr float kLeftBreakpoint = 1120.0f;
constexpr float kStackBreakpoint = 900.0f;

} // namespace iws::theme
