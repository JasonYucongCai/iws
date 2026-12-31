#pragma once
#include <string>
#include <vector>

#include "imgui.h"

namespace iws::ui::widgets {

struct RichSpan {
  std::string text;
  ImU32 color = 0;
  bool bold = false;
  bool italic = false;
  bool code = false;
  bool strikethrough = false;
  bool link = false;
  int heading = 0; // 1..6 (markdown headings)
};

// Word-wrapped spans with font/colour/link/code styling. Returns the index of a clicked link
// span, or -1.
int RichText(const std::vector<RichSpan>& spans, float wrap_width);

} // namespace iws::ui::widgets
