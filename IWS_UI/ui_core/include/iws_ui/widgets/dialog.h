#pragma once
#include "imgui.h"

namespace iws::ui::widgets {

// Modal dialog <= 540 logical px, title + X, Esc closes unless busy (INV 2.7).
// Returns false when the dialog is not open. Always pair with EndDialog() when true.
bool BeginDialog(const char* id, const char* title, bool* open, bool busy = false,
                 float width = 540.0f);
void EndDialog();

} // namespace iws::ui::widgets
