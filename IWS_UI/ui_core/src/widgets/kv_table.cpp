#include "iws_ui/widgets/kv_table.h"

#include "imgui.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/theme/tokens.h"

namespace iws::ui::widgets {

void KeyValueTable(const std::vector<std::pair<std::string, std::string>>& rows) {
  if (!ImGui::BeginTable("##kv", 2, ImGuiTableFlags_SizingStretchProp | ImGuiTableFlags_NoSavedSettings)) {
    return;
  }
  ImGui::TableSetupColumn("k", ImGuiTableColumnFlags_WidthFixed, theme::dp(90));
  ImGui::TableSetupColumn("v", ImGuiTableColumnFlags_WidthStretch);
  for (const auto& row : rows) {
    ImGui::TableNextRow();
    ImGui::TableNextColumn();
    ImGui::PushStyleColor(ImGuiCol_Text, ImGui::ColorConvertU32ToFloat4(theme::colors::muted));
    ImGui::TextUnformatted(row.first.c_str());
    ImGui::PopStyleColor();
    ImGui::TableNextColumn();
    ImGui::TextUnformatted(row.second.c_str());
  }
  ImGui::EndTable();
}

} // namespace iws::ui::widgets
