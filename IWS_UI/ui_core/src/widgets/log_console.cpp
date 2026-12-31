#include "iws_ui/widgets/log_console.h"

#include "iws_ui/theme/fonts.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"

namespace iws::ui::widgets {

void LogConsole::append(const std::string& line) {
  lines_.push_back(line);
  while (lines_.size() > max_lines_) lines_.pop_front();
  auto_scroll_ = true;
}

void LogConsole::draw(const char* id, ImVec2 size) {
  ImGui::PushStyleColor(ImGuiCol_ChildBg, ImGui::ColorConvertU32ToFloat4(theme::colors::pre_bg));
  if (ImGui::BeginChild(id, size, ImGuiChildFlags_Borders)) {
    ImGui::PushFont(theme::fonts().mono, theme::kMonoSize);
    if (ImGuiListClipper clipper; (clipper.Begin(static_cast<int>(lines_.size())), true)) {
      while (clipper.Step()) {
        for (int i = clipper.DisplayStart; i < clipper.DisplayEnd; ++i) {
          ImGui::TextUnformatted(lines_[static_cast<size_t>(i)].c_str());
        }
      }
    }
    if (auto_scroll_ && ImGui::GetScrollY() >= ImGui::GetScrollMaxY() - theme::dp(4)) {
      ImGui::SetScrollHereY(1.0f);
    }
    ImGui::PopFont();
  }
  ImGui::EndChild();
  ImGui::PopStyleColor();
}

} // namespace iws::ui::widgets
