#pragma once
#include "imgui.h"

namespace iws::ui::widgets {

struct SwitchOpts {
  bool disabled = false;
  const char* state_text = nullptr; // "On"/"Off"/"Loading"/"Unavailable"
  bool label_before = true;
};

// 34x20 track, 14 knob (INV 4). Returns true when toggled.
bool Switch(const char* label, bool* value, SwitchOpts opts = {});

} // namespace iws::ui::widgets
