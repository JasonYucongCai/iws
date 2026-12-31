#pragma once
#include <string>

#include "imgui.h"

namespace iws::ui::widgets {

// InputTextWithHint + search icon + clear. Returns true when the value changed.
bool SearchField(const char* id, std::string* text, const char* hint, float width = 0.0f);

} // namespace iws::ui::widgets
