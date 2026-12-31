#pragma once
// Injected through IMGUI_USER_CONFIG. Never edit _source/imgui/imconfig.h (TECH 5.4).
#define IMGUI_DISABLE_OBSOLETE_FUNCTIONS // fail fast on deprecated API
#define IMGUI_USE_WCHAR32                // full Unicode (CJK, emoji, math symbols) in fonts and input
#define IMGUI_DEFINE_MATH_OPERATORS      // ImVec2 arithmetic in IWS widgets

namespace iws::ui::detail {
[[noreturn]] void imgui_assert_failed(const char* expr, const char* file, int line);
}

#define IM_ASSERT(_EXPR) ((_EXPR) ? (void)0 : ::iws::ui::detail::imgui_assert_failed(#_EXPR, __FILE__, __LINE__))
