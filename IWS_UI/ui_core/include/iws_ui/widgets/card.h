#pragma once
#include "imgui.h"

namespace iws::ui::widgets {

// Rounded 8, border `line`, optional shadow. Always pair with EndCard().
bool BeginCard(const char* id, ImVec2 size = ImVec2(0, 0));
void EndCard();

} // namespace iws::ui::widgets
