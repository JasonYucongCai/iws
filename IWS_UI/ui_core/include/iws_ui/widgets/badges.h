#pragma once
#include <string>

#include "imgui.h"

namespace iws::ui::widgets {

enum class PillTone { Ok, Warn, Error, Neutral };

void Pill(const char* text, PillTone tone = PillTone::Neutral);
void PillWithCode(const char* text, const char* code, PillTone tone = PillTone::Neutral);
void Badge(const char* text, ImU32 background, ImU32 foreground);
void StatusDot(ImU32 color, bool with_ring = true);

// Ready/idle dot + text ("Local service ready" / "Connected locally" ...).
void StatusLine(bool ready, const char* text);

} // namespace iws::ui::widgets
