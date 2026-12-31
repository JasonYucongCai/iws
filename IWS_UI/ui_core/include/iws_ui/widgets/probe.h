#pragma once
#include <string>
#include <vector>

#include "imgui.h"

// Test probe registry (TECH 10.3, 12.3): interactive widgets register their label and rect so that
// headless UI tests can find them by accessible name.
namespace iws::ui::probe {

struct Entry {
  std::string label;
  std::string kind;
  ImVec4 rect; // x, y, w, h in screen coordinates
};

void clear();
void add(const char* label, const char* kind, ImVec4 rect);
const std::vector<Entry>& entries();
const Entry* find(const std::string& label);

} // namespace iws::ui::probe

#define IWS_PROBE(label, rect, kind) ::iws::ui::probe::add((label), (kind), (rect))
