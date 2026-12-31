#pragma once
#include "imgui.h"

namespace iws::ui::widgets {

// Indeterminate spinner with optional label.
void Spinner(const char* label = nullptr);
// "Loading local workspace" sweep bar (INV 1). t in [0,1]; t < 0 for indeterminate.
void LoadingBar(float t, float width = 0.0f);

} // namespace iws::ui::widgets
