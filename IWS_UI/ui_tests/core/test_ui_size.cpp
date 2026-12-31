// Automatic UI scaling policy (IWS_UI/ui_size/UI_SIZE_SCALING.md).
#include <cmath>
#include <cstdio>

#include "iws_size/ui_scale.h"
#include "iws_test.h"

using namespace iws::size;

namespace {

bool near(float a, float b, float eps = 0.002f) { return std::fabs(a - b) <= eps; }

DisplayMetrics make_display(float content_scale, int pixel_w, int pixel_h, int usable_w,
                            int usable_h) {
  DisplayMetrics display;
  display.content_scale = content_scale;
  display.pixel_width = pixel_w;
  display.pixel_height = pixel_h;
  display.usable_width = usable_w;
  display.usable_height = usable_h;
  return display;
}

} // namespace

IWS_TEST(ui_size, reference_display_is_scale_one) {
  const DisplayMetrics display = make_display(1.0f, 1920, 1080, 1920, 1040);
  const UiScale scale = compute_scale(display, WindowMetrics{1440.0f, 900.0f}, 1.0f);
  IWS_CHECK(near(scale.resolution_scale, 1.0f));
  IWS_CHECK(near(scale.auto_scale, 1.0f));
  IWS_CHECK(near(scale.window_factor, 1.0f));
  IWS_CHECK(near(scale.user_zoom, 1.0f));
  IWS_CHECK(near(scale.layout_scale, 1.0f));

  const Size2 window = default_window_size(display);
  IWS_CHECK_EQ(window.width, 1440);
  IWS_CHECK_EQ(window.height, 900);

  const Size2 minimum = minimum_window_size(scale);
  IWS_CHECK_EQ(minimum.width, 960);
  IWS_CHECK_EQ(minimum.height, 600);
}

IWS_TEST(ui_size, four_k_at_100_percent_doubles_the_layout) {
  const DisplayMetrics display = make_display(1.0f, 3840, 2160, 3840, 2100);
  const Size2 window = default_window_size(display);
  IWS_CHECK_EQ(window.width, 2880); // 1440 * 2
  IWS_CHECK_EQ(window.height, 1800);

  const UiScale scale =
      compute_scale(display, WindowMetrics{static_cast<float>(window.width),
                                           static_cast<float>(window.height)},
                    1.0f);
  IWS_CHECK(near(scale.resolution_scale, 2.0f));
  IWS_CHECK(near(scale.auto_scale, 2.0f));
  IWS_CHECK(near(scale.window_factor, 1.0f));
  IWS_CHECK(near(scale.layout_scale, 2.0f));

  const Size2 minimum = minimum_window_size(scale);
  IWS_CHECK_EQ(minimum.width, 1920);
  IWS_CHECK_EQ(minimum.height, 1200);
}

IWS_TEST(ui_size, four_k_at_150_percent_counts_the_os_scale_once) {
  // 3840x2160 at 150 %: content scale 1.5, usable work area 2560x1400 points.
  const DisplayMetrics display = make_display(1.5f, 3840, 2160, 2560, 1400);
  const UiScale auto_scale = compute_auto_scale(display);
  IWS_CHECK(near(auto_scale.resolution_scale, 2.0f));
  IWS_CHECK(near(auto_scale.auto_scale, 2.0f / 1.5f)); // 1.333, not 2.0 or 3.0
  IWS_CHECK(near(auto_scale.window_factor, 1.0f));

  const Size2 window = default_window_size(display);
  IWS_CHECK_EQ(window.width, 1920); // 1440 * 1.333
  IWS_CHECK_EQ(window.height, 1200);

  const UiScale scale =
      compute_scale(display, WindowMetrics{static_cast<float>(window.width),
                                           static_cast<float>(window.height)},
                    1.0f);
  IWS_CHECK(near(scale.layout_scale, 2.0f / 1.5f));
}

IWS_TEST(ui_size, qhd_at_100_percent_scales_by_area) {
  const DisplayMetrics display = make_display(1.0f, 2560, 1440, 2560, 1400);
  const UiScale scale = compute_auto_scale(display);
  IWS_CHECK(near(scale.resolution_scale, 4.0f / 3.0f));
  IWS_CHECK(near(scale.auto_scale, 4.0f / 3.0f));
}

IWS_TEST(ui_size, tiny_display_never_shrinks_below_the_clamp) {
  // 1366x768 is below the 1920x1080 reference; the auto scale never drops under min_auto_scale and
  // in practice stays at 1.0 (the OS scaling is trusted as-is).
  const DisplayMetrics display = make_display(1.0f, 1366, 768, 1366, 728);
  const UiScale scale = compute_auto_scale(display);
  IWS_CHECK(scale.resolution_scale < 1.0f);
  IWS_CHECK(near(scale.auto_scale, 1.0f));

  const Size2 window = default_window_size(display);
  IWS_CHECK(window.width <= static_cast<int>(1366.0f * 0.9f) + 1);
  IWS_CHECK(window.height <= static_cast<int>(728.0f * 0.9f) + 1);
  IWS_CHECK(window.width >= 960);
}

IWS_TEST(ui_size, small_window_reduces_the_scale_within_bounds) {
  const DisplayMetrics display = make_display(1.0f, 1920, 1080, 1920, 1040);
  const UiScale scale = compute_scale(display, WindowMetrics{1000.0f, 700.0f}, 1.0f);
  IWS_CHECK(near(scale.auto_scale, 1.0f));
  IWS_CHECK(near(scale.window_factor, 0.85f)); // clamped from ~0.735
  IWS_CHECK(near(scale.layout_scale, 0.85f));
  const Size2 minimum = minimum_window_size(scale);
  IWS_CHECK_EQ(minimum.width, 816);  // 960 * 0.85
  IWS_CHECK_EQ(minimum.height, 510); // 600 * 0.85
}

IWS_TEST(ui_size, maximized_window_grows_the_scale_within_bounds) {
  const DisplayMetrics display = make_display(1.0f, 1920, 1080, 1920, 1040);
  const UiScale big = compute_scale(display, WindowMetrics{1920.0f, 1040.0f}, 1.0f);
  IWS_CHECK(near(big.window_factor, 1.20f)); // clamped from ~1.24
  IWS_CHECK(near(big.layout_scale, 1.20f));
}

IWS_TEST(ui_size, user_zoom_multiplies_and_clamps) {
  const DisplayMetrics display = make_display(1.0f, 1920, 1080, 1920, 1040);
  const WindowMetrics window{1440.0f, 900.0f};
  IWS_CHECK(near(compute_scale(display, window, 1.5f).layout_scale, 1.5f));
  const UiScale zoomed_in = compute_scale(display, window, 5.0f);
  IWS_CHECK(near(zoomed_in.user_zoom, 2.0f)); // clamped to 200 %
  IWS_CHECK(near(zoomed_in.layout_scale, 2.0f));
  const UiScale zoomed_out = compute_scale(display, window, 0.1f);
  IWS_CHECK(near(zoomed_out.user_zoom, 0.75f)); // clamped to 75 %
  IWS_CHECK(near(zoomed_out.layout_scale, 0.75f));

  IWS_CHECK(near(clamp_user_zoom(0.0f), 1.0f));
  IWS_CHECK(near(clamp_user_zoom(-2.0f), 1.0f));
  IWS_CHECK(near(clamp_user_zoom(1.25f), 1.25f));
}

IWS_TEST(ui_size, layout_scale_is_clamped_to_the_policy_range) {
  SizePolicy policy;
  policy.max_auto_scale = 4.0f;
  policy.max_layout_scale = 3.0f;
  const DisplayMetrics display = make_display(1.0f, 7680, 4320, 7680, 4200);
  const UiScale scale = compute_scale(display, WindowMetrics{20000.0f, 12000.0f}, 2.0f, policy);
  IWS_CHECK(near(scale.layout_scale, 3.0f));
}

IWS_TEST(ui_size, responsive_breakpoints_are_design_units) {
  const DisplayMetrics display = make_display(1.0f, 3840, 2160, 3840, 2100);
  const UiScale scale = compute_scale(display, WindowMetrics{2880.0f, 1800.0f}, 1.0f);
  IWS_CHECK(near(scale.layout_scale, 2.0f));
  // A 2240-point wide window at scale 2 is 1120 design units: the left-column breakpoint.
  IWS_CHECK(near(to_design_units(2240.0f, scale), 1120.0f));
  IWS_CHECK(near(to_design_units(1800.0f, scale), 900.0f));
}

IWS_TEST(ui_size, round_dimension_is_always_positive) {
  IWS_CHECK_EQ(round_dimension(0.0f), 1);
  IWS_CHECK_EQ(round_dimension(-50.0f), 1);
  IWS_CHECK_EQ(round_dimension(0.4f), 1);
  IWS_CHECK_EQ(round_dimension(1229.4f), 1229);
  IWS_CHECK_EQ(round_dimension(655.2f), 655);
}
