# `IWS_UI/ui_size` — automatic UI size policy

Small, dependency-free C++20 library that computes the UI layout scale from the display
resolution, the OS content scale (DPI) and the current window size, plus the default and minimum
window sizes. It is used by the IWS UI (`ui_core/` for the window, theme and shell; `iws_ui/` for the
shell policy) so the interface stays readable and well
proportioned on any monitor; any other program embedding `ui_core` can use the same policy.

- **Design document / model / example table:** [UI_SIZE_SCALING.md](UI_SIZE_SCALING.md)
- **Public header:** `include/iws_size/ui_scale.h`
- **Implementation:** `src/ui_scale.cpp`
- **CMake target:** `iws_ui_size_lib`, built from this folder's `CMakeLists.txt` (added by the top-level
  `IWS_UI/CMakeLists.txt`) and linked into `iws_ui_core_lib`
- **Tests:** `IWS_UI/ui_tests/core/test_ui_size.cpp`

## Quick use

```cpp
#include "iws_size/ui_scale.h"

iws::size::DisplayMetrics display;   // from platform::Window::display_metrics()
display.content_scale = 2.0f;        // OS scale
display.pixel_width = 3840;          // native pixels
display.pixel_height = 2160;
display.usable_width = 1920;         // work area in points
display.usable_height = 1040;

iws::size::WindowMetrics window{1440.0f, 900.0f}; // ImGui DisplaySize (points)

const iws::size::UiScale scale = iws::size::compute_scale(display, window, /*user_zoom=*/1.0f);
// scale.layout_scale -> multiply every logical size and set ImGuiStyle::FontScaleMain

const iws::size::Size2 window_size = iws::size::default_window_size(display);   // in points
const iws::size::Size2 min_size = iws::size::minimum_window_size(scale);        // in points
```

The library has no ImGui or SDL dependency and is fully unit-tested, so it can be reused by tools,
tests and other front ends that share the IWS look.
