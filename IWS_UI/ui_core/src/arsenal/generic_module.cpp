#include "iws_ui/arsenal/arsenal_module.h"

#include "iws_ui/theme/theme.h"
#include "iws_ui/widgets/banner.h"
#include "iws_ui/widgets/buttons.h"
#include "iws_ui/widgets/text.h"

namespace iws::ui {

void GenericArsenalModule::draw(ImVec2 available) {
  (void)available;
  widgets::Eyebrow("Native arsenal module");
  widgets::Heading(1, std::string(descriptor_.title).c_str());
  if (!descriptor_.summary.empty()) widgets::MutedText(std::string(descriptor_.summary).c_str());
  ImGui::Spacing();

  std::string folder = std::string(descriptor_.arsenal_folder);
  if (!folder.empty()) {
    widgets::MonoMuted(folder.c_str());
  }

  ImGui::Spacing();
  if (!backend_note_.empty()) {
    widgets::Banner(backend_note_.c_str(), widgets::BannerKind::Info);
    ImGui::Spacing();
  }
  widgets::MutedText(
      "This module is registered with the shell. Its native views are built in PLAN Phase 6 "
      "(arsenal_ui/README.md) and need the backend pattern(s) listed in its README.");
  ImGui::Spacing();
  if (ctx_ && ctx_->iws_api == nullptr) {
    widgets::MutedText("No IWS API backend is attached (standalone mode).");
  }
  if (widgets::Button("Request redraw check", widgets::ButtonKind::Quiet)) {
    if (ctx_ && ctx_->request_redraw) ctx_->request_redraw();
  }
}

} // namespace iws::ui
