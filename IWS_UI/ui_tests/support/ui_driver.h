#pragma once
#include <functional>
#include <string>

#include "imgui.h"
#include "iws_ui/widgets/probe.h"

// Headless ImGui driver (TECH 10.3, 12.3): runs frames with imgui_impl_null and can click or key
// widgets by their probe label, so UI tests need no window, GL context or display.
namespace iws_test {

class UiDriver {
 public:
  using DrawFn = std::function<void()>;

  UiDriver();
  ~UiDriver();
  UiDriver(const UiDriver&) = delete;
  UiDriver& operator=(const UiDriver&) = delete;

  // One frame: clears the probe registry, runs `draw`, then renders.
  void frame(const DrawFn& draw);
  void frames(int count, const DrawFn& draw);

  // Probes recorded by the last frame.
  const iws::ui::probe::Entry* find(const std::string& label) const;
  bool exists(const std::string& label) const;

  // Moves the mouse to the centre of the probed widget and clicks it (press frame, release frame).
  // Returns false when the label was not found.
  bool click(const std::string& label, const DrawFn& draw);

  // Presses and releases a key over two frames.
  void press_key(ImGuiKey key, const DrawFn& draw);

  // Types UTF-8 text into the currently focused text field.
  void type_text(const std::string& text, const DrawFn& draw);

  ImVec2 display_size() const { return ImVec2(1920.0f, 1080.0f); }
};

} // namespace iws_test
