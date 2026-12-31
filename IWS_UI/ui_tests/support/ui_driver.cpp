#include "ui_driver.h"

#include "imgui.h"
#include "imgui_impl_null.h"
#include "iws_ui/theme/theme.h"
#include "iws_ui/widgets/probe.h"

namespace iws_test {

UiDriver::UiDriver() {
  ImGui::CreateContext();
  ImGuiIO& io = ImGui::GetIO();
  io.DisplaySize = display_size();
  io.DeltaTime = 1.0f / 60.0f;
  io.IniFilename = nullptr;
  io.ConfigFlags |= ImGuiConfigFlags_NavEnableKeyboard;
  ImGui_ImplNull_Init();
  iws::theme::apply(1.0f);
}

UiDriver::~UiDriver() {
  ImGui_ImplNull_Shutdown();
  ImGui::DestroyContext();
}

void UiDriver::frame(const DrawFn& draw) {
  ImGuiIO& io = ImGui::GetIO();
  io.DeltaTime = 1.0f / 60.0f;
  ImGui_ImplNull_NewFrame();
  ImGui::NewFrame();
  iws::ui::probe::clear();
  if (draw) draw();
  ImGui::Render();
}

void UiDriver::frames(int count, const DrawFn& draw) {
  for (int i = 0; i < count; ++i) frame(draw);
}

const iws::ui::probe::Entry* UiDriver::find(const std::string& label) const {
  return iws::ui::probe::find(label);
}

bool UiDriver::exists(const std::string& label) const { return find(label) != nullptr; }

bool UiDriver::click(const std::string& label, const DrawFn& draw) {
  const auto* entry = find(label);
  if (!entry) return false;
  const float x = entry->rect.x + entry->rect.z * 0.5f;
  const float y = entry->rect.y + entry->rect.w * 0.5f;

  ImGuiIO& io = ImGui::GetIO();
  io.AddMousePosEvent(x, y);
  frame(draw); // hover
  io.AddMousePosEvent(x, y);
  io.AddMouseButtonEvent(0, true);
  frame(draw); // press
  io.AddMousePosEvent(x, y);
  io.AddMouseButtonEvent(0, false);
  frame(draw); // release -> the widget activates
  return true;
}

void UiDriver::press_key(ImGuiKey key, const DrawFn& draw) {
  ImGuiIO& io = ImGui::GetIO();
  io.AddKeyEvent(key, true);
  frame(draw);
  io.AddKeyEvent(key, false);
  frame(draw);
}

void UiDriver::type_text(const std::string& text, const DrawFn& draw) {
  ImGui::GetIO().AddInputCharactersUTF8(text.c_str());
  frame(draw);
}

} // namespace iws_test
