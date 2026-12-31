#pragma once
#include "imgui.h"

namespace iws::ui::widgets {

enum class ButtonKind { Primary, Quiet, Danger, Stop, Link };

// Themed button. Returns true when clicked. `size` = ImVec2(0,0) for auto.
bool Button(const char* label, ButtonKind kind = ButtonKind::Quiet, ImVec2 size = ImVec2(0, 0));

} // namespace iws::ui::widgets
