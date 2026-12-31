#pragma once
#include <string>

#include "imgui.h"

namespace iws::ui::widgets {

// Typography of INV 4 (TECH 10.4 text.h).
void Eyebrow(const char* text);
void Heading(int level, const char* text); // 1 = H1 (21), 2 = H2 (18), 3 = H3 (14)
void AuthHeading(const char* text);
void MutedText(const char* text);
void MonoText(const char* text);
void MonoMuted(const char* text);

} // namespace iws::ui::widgets
