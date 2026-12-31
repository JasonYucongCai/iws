#include "iws_size/ui_scale.h"

#include <algorithm>
#include <cmath>

namespace iws::size {
namespace {

float clampf(float value, float low, float high) {
  if (low > high) std::swap(low, high);
  if (value < low) return low;
  if (value > high) return high;
  return value;
}

float positive(float value, float fallback) { return value > 0.0f ? value : fallback; }

} // namespace

float clamp_user_zoom(float zoom, const SizePolicy& policy) {
  if (!(zoom > 0.0f)) return 1.0f;
  return clampf(zoom, policy.min_user_zoom, policy.max_user_zoom);
}

int round_dimension(float value) {
  if (!(value > 1.0f)) return 1;
  return static_cast<int>(std::lround(value));
}

UiScale compute_auto_scale(const DisplayMetrics& display, const SizePolicy& policy) {
  UiScale scale;

  const float reference_w = positive(policy.reference_pixel_width, 1920.0f);
  const float reference_h = positive(policy.reference_pixel_height, 1080.0f);
  const float pixel_w = positive(static_cast<float>(display.pixel_width), reference_w);
  const float pixel_h = positive(static_cast<float>(display.pixel_height), reference_h);

  // Geometric mean of the linear resolution ratios: scales by display area instead of a single
  // axis so ultrawide and 16:10 displays do not produce extreme values.
  scale.resolution_scale = std::sqrt((pixel_w / reference_w) * (pixel_h / reference_h));

  // The OS content scale already enlarges points on high-DPI displays, so the extra factor is the
  // resolution ratio divided by it; never below 1.0 (the OS scaling is trusted as-is).
  const float content = positive(display.content_scale, 1.0f);
  const float correction = std::max(1.0f, scale.resolution_scale / content);
  scale.auto_scale = clampf(correction, policy.min_auto_scale, policy.max_auto_scale);
  scale.window_factor = 1.0f;
  return scale;
}

UiScale compute_scale(const DisplayMetrics& display, const WindowMetrics& window, float user_zoom,
                      const SizePolicy& policy) {
  UiScale scale = compute_auto_scale(display, policy);

  // The window is compared against the default window at this auto scale (design * auto_scale), so
  // maximizing an ordinary window grows the UI only mildly (clamped) and a small window keeps the
  // layout usable instead of shrinking text without limit.
  const float base_w = positive(policy.design_width * scale.auto_scale, 1.0f);
  const float base_h = positive(policy.design_height * scale.auto_scale, 1.0f);
  const float window_w = positive(window.width, base_w);
  const float window_h = positive(window.height, base_h);
  const float raw_factor = std::sqrt((window_w / base_w) * (window_h / base_h));
  scale.window_factor = clampf(raw_factor, policy.min_window_factor, policy.max_window_factor);

  scale.user_zoom = clamp_user_zoom(user_zoom, policy);
  const float layout = scale.auto_scale * scale.window_factor * scale.user_zoom;
  scale.layout_scale = clampf(layout, policy.min_layout_scale, policy.max_layout_scale);
  return scale;
}

Size2 default_window_size(const DisplayMetrics& display, const SizePolicy& policy) {
  const UiScale auto_scale = compute_auto_scale(display, policy);
  const float content = positive(display.content_scale, 1.0f);
  const float usable_w = display.usable_width > 0
                             ? static_cast<float>(display.usable_width)
                             : positive(static_cast<float>(display.pixel_width) / content, 1280.0f);
  const float usable_h = display.usable_height > 0
                             ? static_cast<float>(display.usable_height)
                             : positive(static_cast<float>(display.pixel_height) / content, 720.0f);
  const float fraction = clampf(policy.default_window_fraction, 0.2f, 1.0f);

  float width = policy.design_width * auto_scale.auto_scale;
  float height = policy.design_height * auto_scale.auto_scale;

  // Never exceed the usable work area of the display.
  width = std::min(width, usable_w * fraction);
  height = std::min(height, usable_h * fraction);

  // But do not start below the minimum window size when it fits.
  const Size2 minimum = minimum_window_size(auto_scale, policy);
  width = std::max(width, std::min(static_cast<float>(minimum.width), usable_w * fraction));
  height = std::max(height, std::min(static_cast<float>(minimum.height), usable_h * fraction));

  return Size2{round_dimension(width), round_dimension(height)};
}

Size2 minimum_window_size(const UiScale& scale, const SizePolicy& policy) {
  const float layout = positive(scale.layout_scale, 1.0f);
  return Size2{round_dimension(policy.minimum_window_width * layout),
               round_dimension(policy.minimum_window_height * layout)};
}

float to_design_units(float points, const UiScale& scale) {
  const float layout = positive(scale.layout_scale, 1.0f);
  return points / layout;
}

} // namespace iws::size
