#include "iws_ui/widgets/probe.h"

namespace iws::ui::probe {
namespace {
std::vector<Entry> g_entries;
} // namespace

void clear() { g_entries.clear(); }

void add(const char* label, const char* kind, ImVec4 rect) {
  if (!label || !*label) return;
  Entry e;
  e.label = label;
  e.kind = kind ? kind : "";
  e.rect = rect;
  g_entries.push_back(std::move(e));
}

const std::vector<Entry>& entries() { return g_entries; }

const Entry* find(const std::string& label) {
  for (auto it = g_entries.rbegin(); it != g_entries.rend(); ++it) {
    if (it->label == label) return &*it;
  }
  return nullptr;
}

} // namespace iws::ui::probe
