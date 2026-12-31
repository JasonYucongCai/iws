#pragma once
// IWS UI size policy — automatic UI scaling from display resolution, DPI and window size.
//
// Pure math: no ImGui, SDL or OS dependency, so any program that embeds the IWS UI library can use
// it and unit-test it. The model is described in ../UI_SIZE_SCALING.md.
//
// Units: "points" are the OS logical pixels ImGui uses (io.DisplaySize); "pixels" are the physical
// display pixels; the framebuffer scale (pixels per point) is applied by the renderer, not here.
namespace iws::size {

// Metrics of the display that hosts the UI window.
struct DisplayMetrics {
  float content_scale = 1.0f; // OS content scale for the display (SDL_GetDisplayContentScale)
  int pixel_width = 1920;     // native display resolution in physical pixels
  int pixel_height = 1080;
  int usable_width = 1920;    // work area (excluding task bar / dock) in points
  int usable_height = 1040;
};

// Metrics of the UI window itself.
struct WindowMetrics {
  float width = 1440.0f; // window client size in points (ImGui DisplaySize.x)
  float height = 900.0f;
};

// Tunable constants of the policy. The defaults are the IWS design values.
struct SizePolicy {
  float design_width = 1440.0f;  // INV §1 shell layout design size, in points at scale 1
  float design_height = 900.0f;

  // Display resolution at which no extra scale is added on top of the OS content scale.
  float reference_pixel_width = 1920.0f;
  float reference_pixel_height = 1080.0f;

  float min_auto_scale = 0.75f; // clamp of the display-derived auto scale
  float max_auto_scale = 2.0f;

  float min_window_factor = 0.85f; // how much the window size may shrink the scale
  float max_window_factor = 1.20f; // and grow it

  float min_user_zoom = 0.75f; // Ctrl +/-/0 zoom range
  float max_user_zoom = 2.0f;

  float min_layout_scale = 0.60f; // final clamp of auto * window * zoom
  float max_layout_scale = 3.0f;

  // TECH §9.5 minimum window (logical design units, multiplied by the layout scale).
  float minimum_window_width = 960.0f;
  float minimum_window_height = 600.0f;

  // Default window at start-up: at most this fraction of the usable work area.
  float default_window_fraction = 0.90f;
};

// Result of the size computation. `layout_scale` is the multiplier for every logical size (dp) and
// for fonts (FontScaleMain); `auto_scale` is the display-derived part without user zoom.
struct UiScale {
  float resolution_scale = 1.0f; // sqrt(area ratio) of the native resolution vs the reference
  float auto_scale = 1.0f;       // display-derived scale in points (includes OS content scale)
  float window_factor = 1.0f;    // adaptation to the current window size (0.85 .. 1.20)
  float user_zoom = 1.0f;        // user zoom (Ctrl +/-/0), 0.75 .. 2.0
  float layout_scale = 1.0f;     // auto_scale * window_factor * user_zoom, clamped
};

struct Size2 {
  int width = 0;
  int height = 0;
};

// Computes the scale for a display + window + user zoom. `window` is the window client size in
// points (ImGui DisplaySize), not pixels.
UiScale compute_scale(const DisplayMetrics& display, const WindowMetrics& window, float user_zoom,
                      const SizePolicy& policy = {});

// The display-derived part only (window_factor is 1): used to size the default window.
UiScale compute_auto_scale(const DisplayMetrics& display, const SizePolicy& policy = {});

// Clamps a user zoom value to the policy range.
float clamp_user_zoom(float zoom, const SizePolicy& policy = {});

// Default window size in points: design size * auto scale, clamped to the usable work area.
Size2 default_window_size(const DisplayMetrics& display, const SizePolicy& policy = {});

// Minimum window size in points for a layout scale (design minimum * layout scale).
Size2 minimum_window_size(const UiScale& scale, const SizePolicy& policy = {});

// Converts a length in points to design units for the current layout scale (e.g. the INV §1
// responsive breakpoints 1120 / 900 are design units).
float to_design_units(float points, const UiScale& scale);

// Rounds and clamps to a sane positive integer.
int round_dimension(float value);

} // namespace iws::size
