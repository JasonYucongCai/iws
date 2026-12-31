#pragma once
#include <string>

#include "imgui.h"
#include "iws_size/ui_scale.h"
#include "iws_ui/core/result.h"

struct SDL_Window;
union SDL_Event;

namespace iws::platform {

struct WindowConfig {
  std::string title = "IWS \xE2\x80\x94 Information Welfare System";
  // Window client size in points. 0 (default) = compute from the display with ui_size: the design
  // size 1440x900 scaled by the automatic display scale, clamped to the usable work area.
  int width = 0;
  int height = 0;
  bool hidden = true;
  bool vsync = true;
};

// SDL3 window + OpenGL 3.3 core context + ImGui backends (TECH 7.1).
class Window {
 public:
  Window();
  ~Window();
  Window(const Window&) = delete;
  Window& operator=(const Window&) = delete;

  core::Result<void> create(const WindowConfig& config);
  void destroy();
  bool valid() const { return window_ != nullptr; }

  SDL_Window* handle() const { return window_; }

  // Returns true when the application should quit.
  bool process_event(const SDL_Event& event);
  void begin_frame();
  // Renders and presents the frame. When screenshot_path is set, the back buffer is saved to PNG
  // before presenting (TECH 7.7).
  void end_frame(const std::string* screenshot_path = nullptr);
  void show();
  void set_minimum_size(int w, int h);
  void set_ini_path(const std::string& path);

  // OS content scale of the window's display (points -> pixels factor, e.g. 1.5 for 150%).
  float content_scale() const { return content_scale_; }
  ImVec2 logical_size() const;
  ImVec2 pixel_size() const;

  // Metrics of the display hosting the window (resolution, content scale, usable work area).
  // Safe to call before create(): returns 1920x1080 defaults. Refreshed on display/scale/move
  // events (IWS_UI/ui_size/UI_SIZE_SCALING.md).
  iws::size::DisplayMetrics display_metrics() const { return metrics_; }

  // Sets the minimum window size to the ui_size minimum for `layout_scale` (TECH §9.5 minimum
  // 960x600 design units scaled), never larger than the usable work area.
  void apply_minimum_layout_size(float layout_scale);

  // Reads the back buffer and writes a PNG (TECH 7.7). Returns false on failure.
  bool save_screenshot(const std::string& path);

 private:
  void refresh_display_metrics();

  SDL_Window* window_ = nullptr;
  void* gl_context_ = nullptr;
  bool imgui_backends_ = false;
  float content_scale_ = 1.0f;
  iws::size::DisplayMetrics metrics_;
  bool should_close_ = false;
  std::string ini_path_;
};

} // namespace iws::platform
