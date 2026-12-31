#include "iws_ui/widgets/rich_text.h"

#include <cfloat>
#include <string>

#include "iws_ui/theme/fonts.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"

namespace iws::ui::widgets {

int RichText(const std::vector<RichSpan>& spans, float wrap_width) {
  ImDrawList* dl = ImGui::GetWindowDrawList();
  const ImVec2 start = ImGui::GetCursorScreenPos();
  const float width = wrap_width > 0 ? wrap_width : ImGui::GetContentRegionAvail().x;
  ImFont* base_font = ImGui::GetFont();
  const float base_size = ImGui::GetFontSize();

  float x = start.x;
  float y = start.y;
  float line_height = base_size * 1.35f;
  int clicked_link = -1;

  const bool mouse_clicked = ImGui::IsMouseClicked(ImGuiMouseButton_Left) && ImGui::IsWindowHovered();
  const ImVec2 mouse = ImGui::GetIO().MousePos;

  auto newline = [&](float height) {
    x = start.x;
    y += height;
  };

  auto font_for = [&](const RichSpan& span, float& size) {
    ImFont* font = base_font;
    if (span.heading >= 1 && span.heading <= 6) {
      font = theme::fonts().semibold ? theme::fonts().semibold : base_font;
      const float scale_table[] = {1.65f, 1.4f, 1.2f, 1.1f, 1.05f, 1.0f};
      size = base_size * scale_table[span.heading - 1];
      return font;
    }
    if (span.code) {
      font = theme::fonts().mono ? theme::fonts().mono : base_font;
      size = base_size * 0.95f;
      return font;
    }
    if (span.bold) {
      font = theme::fonts().semibold ? theme::fonts().semibold : base_font;
    }
    return font;
  };

  for (std::size_t si = 0; si < spans.size(); ++si) {
    const RichSpan& span = spans[si];
    if (span.text.empty()) continue;

    float size = base_size;
    ImFont* font = font_for(span, size);
    ImU32 color = span.color ? span.color : theme::colors::ink;
    if (span.link) color = theme::colors::green_deep;
    const bool is_heading = span.heading >= 1 && span.heading <= 6;

    if (is_heading && x > start.x + 1.0f) newline(line_height);
    const float row_height = size * 1.35f;
    line_height = row_height > line_height ? row_height : line_height;

    // Break into words, keeping spaces.
    std::size_t pos = 0;
    while (pos < span.text.size()) {
      std::size_t end = pos;
      if (span.text[pos] == '\n') {
        newline(row_height);
        ++pos;
        continue;
      }
      while (end < span.text.size() && span.text[end] != ' ' && span.text[end] != '\n') ++end;
      if (end < span.text.size() && span.text[end] == ' ') ++end;
      const std::string token = span.text.substr(pos, end - pos);
      pos = end;

      const ImVec2 ts = font->CalcTextSizeA(size, FLT_MAX, 0.0f, token.c_str(), nullptr);
      if (x > start.x + 1.0f && x + ts.x > start.x + width) {
        newline(row_height);
      }
      const float baseline_offset = row_height - ts.y;
      const ImVec2 text_pos(x, y + baseline_offset);

      if (span.code) {
        dl->AddRectFilled(ImVec2(x - theme::dp(2), y + theme::dp(1)),
                          ImVec2(x + ts.x + theme::dp(2), y + row_height - theme::dp(1)),
                          theme::colors::code_bg, theme::dp(3));
      }
      dl->AddText(font, size, text_pos, color, token.c_str());

      const ImVec4 rect(x, y, ts.x, row_height);
      if (span.link) {
        dl->AddLine(ImVec2(x, y + row_height - theme::dp(1)),
                    ImVec2(x + ts.x, y + row_height - theme::dp(1)), color, theme::dp(1));
        if (mouse_clicked && mouse.x >= rect.x && mouse.x <= rect.x + rect.z && mouse.y >= rect.y &&
            mouse.y <= rect.y + rect.w) {
          clicked_link = static_cast<int>(si);
        }
      }
      if (span.strikethrough) {
        dl->AddLine(ImVec2(x, y + row_height * 0.5f), ImVec2(x + ts.x, y + row_height * 0.5f),
                    theme::colors::muted, theme::dp(1));
      }
      if (span.italic) {
        // Italic styling: subtle underline-free distinction via muted tone is already applied by caller.
      }
      x += ts.x;
    }
    if (is_heading) {
      newline(row_height);
      line_height = base_size * 1.35f;
    }
  }

  const float total_height = (y - start.y) + line_height * 0.35f;
  ImGui::Dummy(ImVec2(width, total_height > 0 ? total_height : line_height * 0.35f));
  return clicked_link;
}

} // namespace iws::ui::widgets
