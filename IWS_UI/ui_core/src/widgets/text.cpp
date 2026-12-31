#include "iws_ui/widgets/text.h"

#include "iws_ui/theme/fonts.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"

namespace iws::ui::widgets {

void Eyebrow(const char* text) {
  ImGui::PushFont(theme::fonts().mono, theme::kEyebrowSize);
  ImGui::PushStyleColor(ImGuiCol_Text, ImGui::ColorConvertU32ToFloat4(theme::colors::muted));
  ImGui::TextUnformatted(text ? text : "");
  ImGui::PopStyleColor();
  ImGui::PopFont();
}

void Heading(int level, const char* text) {
  float size = theme::kH1Size;
  ImFont* font = theme::fonts().semibold;
  if (level >= 2) {
    size = theme::kDialogH2Size;
    font = theme::fonts().semibold;
  }
  if (level >= 3) {
    size = theme::kH3Size;
    font = theme::fonts().medium;
  }
  ImGui::PushFont(font, size);
  ImGui::TextUnformatted(text ? text : "");
  ImGui::PopFont();
}

void AuthHeading(const char* text) {
  ImGui::PushFont(theme::fonts().semibold, theme::kAuthH1Size);
  ImGui::TextUnformatted(text ? text : "");
  ImGui::PopFont();
}

void MutedText(const char* text) {
  ImGui::PushStyleColor(ImGuiCol_Text, ImGui::ColorConvertU32ToFloat4(theme::colors::muted));
  ImGui::TextUnformatted(text ? text : "");
  ImGui::PopStyleColor();
}

void MonoText(const char* text) {
  ImGui::PushFont(theme::fonts().mono, theme::kMonoSize);
  ImGui::TextUnformatted(text ? text : "");
  ImGui::PopFont();
}

void MonoMuted(const char* text) {
  ImGui::PushFont(theme::fonts().mono, theme::kMonoSize);
  ImGui::PushStyleColor(ImGuiCol_Text, ImGui::ColorConvertU32ToFloat4(theme::colors::muted));
  ImGui::TextUnformatted(text ? text : "");
  ImGui::PopStyleColor();
  ImGui::PopFont();
}

} // namespace iws::ui::widgets
