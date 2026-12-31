#pragma once
#include <deque>
#include <string>

#include "imgui.h"

namespace iws::ui::widgets {

// Bounded ring buffer log view with clipper and auto-scroll (TECH 10.4).
class LogConsole {
 public:
  explicit LogConsole(std::size_t max_lines = 5000) : max_lines_(max_lines) {}
  void append(const std::string& line);
  void clear() { lines_.clear(); }
  void draw(const char* id, ImVec2 size = ImVec2(0, 0));

 private:
  std::deque<std::string> lines_;
  std::size_t max_lines_;
  bool auto_scroll_ = true;
};

} // namespace iws::ui::widgets
