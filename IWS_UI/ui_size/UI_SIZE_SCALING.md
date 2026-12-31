# IWS UI — automatic size scaling (resolution, DPI, window size)

| Field | Value |
|---|---|
| Code | `IWS_UI/ui_size/include/iws_size/ui_scale.h`, `src/ui_scale.cpp` (library `iws_ui_size_lib`) |
| Used by | `IWS_UI/ui_core` — `platform::Window` (display metrics), `theme::apply` (style + fonts); `IWS_UI/iws_ui` — `Shell` (per-frame policy), `iws_ui_core` CLI (`--width`, `--height`, `--scale`) |
| Related | [IWS_UI_TECHNICAL_SPECIFICATION.md](../ui_documents/IWS_UI_TECHNICAL_SPECIFICATION.md) §7.2 (DPI and scaling), §9.4–§9.5 (layout and breakpoints), §13 (command line) |

## 1. Problem

Dear ImGui 1.92 draws in **logical points**; the SDL3/OpenGL backend multiplies by the
framebuffer scale (pixels per point, the OS content scale) when it renders. The IWS shell used to
render at an absolute layout scale of 1:

- On a 4K display with Windows scaling at 100 % the OS reports a content scale of 1.0, so the
  1440×900 window and its 13 px body text stayed tiny on a 3840×2160 screen.
- On a 1366×768 laptop the fixed 1440×900 default window did not fit the screen.
- Resizing the window reflowed the three-column layout but never adapted type size to the window.

The goal is that the UI is readable and well proportioned on **any** screen: the same physical
text size, a default window that fits the current monitor, and a layout that scales with the
window — with a user zoom on top.

## 2. Model

Three independent factors are combined into one `layout_scale`:

```text
resolution_scale = sqrt((pixel_width / 1920) * (pixel_height / 1080))        -- display resolution
auto_scale       = clamp( max(1, resolution_scale / content_scale), 0.75, 2.0 )
window_factor    = clamp( sqrt((win_w / (1440 * auto_scale)) * (win_h / (900 * auto_scale))), 0.85, 1.20 )
layout_scale     = clamp( auto_scale * window_factor * user_zoom, 0.60, 3.0 )
```

| Factor | Source | Why |
|---|---|---|
| `resolution_scale` | Native display mode pixels (`SDL_GetCurrentDisplayMode` → `w*pixel_density` × `h*pixel_density`) relative to the 1920×1080 reference; geometric mean so ultrawide / 16:10 do not explode | A 4K monitor at 100 % has twice the pixels of 1080p per axis |
| `auto_scale` | `resolution_scale / content_scale`, never below 1 | The OS content scale already enlarges points on high-DPI displays; dividing avoids double scaling. `1.0` on normal displays (OS scaling is trusted as-is) |
| `window_factor` | Current window client size in points relative to the default window (`design × auto_scale`) | Maximizing a window grows type mildly (≤ 1.20); a small window shrinks it to keep the layout usable (≥ 0.85) |
| `user_zoom` | Ctrl `+` / `-` / `0`, `--scale <f>` | Accessibility; 0.75 … 2.0 |
| Clamps | `min_window_factor 0.85`, `max_window_factor 1.20`, `min_auto_scale 0.75`, `max_auto_scale 2.0`, `min_layout_scale 0.60`, `max_layout_scale 3.0` | Bound extreme resolutions and tiny windows |

`layout_scale` multiplies **every logical size**: `theme::dp()` (paddings, radii, widths, icon
strokes) and the global font factor (`ImGuiStyle::FontScaleMain`, applied once by ImGui; font
sizes passed to `PushFont` stay unscaled so they are never multiplied twice).

## 3. Example results

Window = default window, zoom 1.0. "Body" = 13 pt base font.

| Display | OS scale | resolution_scale | auto_scale | default window (pt) | window_factor | layout_scale | body (physical px) |
|---|---|---|---|---|---|---|---|
| 1920×1080 | 1.00 | 1.00 | 1.00 | 1440×900 | 1.00 | 1.00 | 13.0 |
| 1920×1080 | 1.25 | 1.00 | 1.00 | 1440×900 | 1.00 | 1.00 | 16.3 |
| 2560×1440 | 1.00 | 1.33 | 1.33 | 1920×1200 | 1.00 | 1.33 | 17.3 |
| 3840×2160 | 1.00 | 2.00 | 2.00 | 2880×1800 | 1.00 | 2.00 | 26.0 |
| 3840×2160 | 1.50 | 2.00 | 1.33 | 1920×1200 | 1.00 | 1.33 | 26.0 |
| 3840×2160 | 2.00 | 2.00 | 1.00 | 1440×900 | 1.00 | 1.00 | 26.0 |
| 1366×768 | 1.00 | 0.71 | 1.00 | 1229×655 | 0.85 | 0.85 | 11.1 |
| 1920×1080 (maximized) | 1.00 | 1.00 | 1.00 | 1920×1080 | 1.20 | 1.20 | 15.6 |
| 1920×1080, zoom 1.5 | 1.00 | 1.00 | 1.00 | 1440×900 | 1.00 | 1.50 | 19.5 |

On every display the physical body text lands at roughly 26 px on 4K (≈ 4 mm on a 27″ panel) and
13–16 px on 1080p, matching the OS's own UI size.

## 4. Default and minimum window

- `default_window_size(display)` = `design (1440×900) × auto_scale`, capped to 90 % of the usable
  work area, but never smaller than the minimum window when that fits.
- `minimum_window_size(scale)` = `960×600 × layout_scale` (TECH §9.5 minimum, scaled).
- Both are applied by `platform::Window` during `create()` / `apply_minimum_layout_size()`; explicit
  `--width` / `--height` and a saved window position still take precedence.

## 5. Integration (where the values are used)

| Stage | File | What happens |
|---|---|---|
| Display metrics | `ui_core/src/platform/window.cpp` | `Window` reads `SDL_GetDisplayContentScale`, `SDL_GetCurrentDisplayMode` (pixels = `w*pixel_density`) and `SDL_GetDisplayUsableBounds` into `iws::size::DisplayMetrics`; refreshed on `SDL_EVENT_WINDOW_DISPLAY_SCALE_CHANGED`, `SDL_EVENT_WINDOW_MOVED` and resize |
| Policy | `iws_ui/src/shell/shell.cpp` (`Shell::update_scale`) | every frame: `compute_scale(display, WindowMetrics{logical_size}, user_zoom, policy)`; when `layout_scale` changes by more than 0.002 → `theme::apply(layout_scale)` |
| Style + fonts | `ui_core/src/theme/theme.cpp` (`theme::apply`) | `style.ScaleAllSizes(1)`, `FontScaleMain = layout_scale`, `FontScaleDpi = 1`, style values = `dp(token)` |
| Sizes in widgets | everywhere | `theme::dp(x)` = `x * layout_scale`; `theme::scale()` returns `layout_scale`; font sizes passed to `PushFont` stay logical (ImGui applies the global factor once) |
| Breakpoints | `shell.cpp` (`draw_shell`) | INV §1/§9.5 breakpoints (1120, 900) are compared in **design units**: `vp->WorkSize.x / theme::scale()` (same as `iws::size::to_design_units`), so a scaled window keeps the same composition |
| CLI | `iws_ui/src/app/main.cpp` | `--width/--height` override the window size (points), `--scale <f>` fixes `layout_scale` (disables the automatic policy, e.g. for screenshots/tests); `IWS_UI_SCALE` env is honoured as `--scale` |
| User zoom | `Shell` (Ctrl `+`/`-`/`0`) | adjusts `user_zoom` (0.75 … 2.0) and recomputes immediately; persisted as `ui.zoom` in `iws_ui_settings.json` |

### Why `PushFont` sizes are not multiplied by `dp()`

In Dear ImGui 1.92 `ImGui::PushFont(font, size)` / `style.FontSizeBase` take an **unscaled** size
and the global factors `style.FontScaleMain * style.FontScaleDpi` are applied on top
(`ImGui::GetFontSize() == FontSizeBase * FontScaleMain * FontScaleDpi`). Passing a `dp()`-scaled
size there would apply the scale twice, so the typography helpers (`widgets/text.cpp`,
`LogConsole`, markdown code blocks) pass `theme::kH1Size` etc. unchanged and rely on
`theme::apply` for scaling. `RichText` sizes runs from `ImGui::GetFontSize()` (already scaled) and
passes them to `CalcTextSizeA` / `AddText`, which take the final scaled pixel size.

## 6. Tuning and overrides

- The policy constants live in `iws::size::SizePolicy` (`ui_scale.h`). They are pure data; tests in
  `IWS_UI/ui_tests/core/test_ui_size.cpp` assert the table in §3.
- `IWS_UI_SCALE=1.25` (or `--scale 1.25`) freezes the layout scale; useful for screenshots, kiosks
  and reproducing a user's view. `--scale` accepts 0.6 … 3.0 (clamped).
- A user whose display is unusual can still use Ctrl `+`/`-` (zoom) and the choice is remembered.
- Multi-monitor: moving the window to another display fires `SDL_EVENT_WINDOW_MOVED`; `Window`
  re-reads that display's metrics and the shell recomputes on the next frame.

## 7. Non-goals and limits

- The policy never reads physical panel size (mm); SDL does not expose it portably. Resolution +
  content scale is a good proxy for current desktop displays.
- The window factor intentionally adapts type size while the user resizes the window (bounded to
  0.85 … 1.20). Users who dislike it can pass `--scale`.
- The 720 px / 370 px mobile breakpoints of INV §4 remain unimplemented (TECH §1.2, D-05); the
  minimum window keeps the 1120 / 900 desktop breakpoints in effect.
- `--screenshot` captures the framebuffer at the current scale; pass `--scale 1` for pixel-stable
  reference images.

## 8. Tests

`IWS_UI/ui_tests/core/test_ui_size.cpp` (CTest label `core`):

- the example table of §3 (1080p 100 %/125 %, 1440p, 4K 100 %/150 %/200 %, 1366×768, maximized);
- zoom clamping (0.75 … 2.0) and layout clamp (0.6 … 3.0);
- default/minimum window sizes fit the usable work area and scale with `layout_scale`;
- `to_design_units` keeps breakpoints stable when the window and scale both change.

`IWS_UI/ui_tests/ui/test_theme.cpp` checks that `theme::apply(scale)` scales style values
and `dp()` by the layout scale, and `IWS_System/system_tests/test_ui_binary.py` verifies that
`--scale` and `--width/--height` reach the running UI.
