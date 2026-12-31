# `ui_tests` — IWS C++ UI test suite

All tests of the native C++ UI live here (TECH §12). Nothing under `iws_ui/` holds test sources; the
`ui_tests/CMakeLists.txt` registers the executables with CTest.

## Layout

```text
ui_tests/
├── CMakeLists.txt                 iws_ui_core_tests, iws_ui_compute_tests, iws_ui_tests, iws_ui_shell_tests + iws_ui_smoke
├── support/
│   ├── iws_test.h                 IWS_TEST / IWS_CHECK / IWS_CHECK_EQ / IWS_REQUIRE (header only)
│   ├── test_main.cpp              registry runner: --filter <substr>, --list
│   ├── ui_driver.h/.cpp           headless ImGui driver on imgui_impl_null (click / press_key / type_text)
│   └── mock_http_server.h/.cpp    scripted loopback HTTP server with request capture
├── core/
│   ├── test_core.cpp              JSON, URL, strings, uuid, time, settings, jobs, API parsers/validators
│   ├── test_api.cpp               IwsApi over MockHttpServer: health, bootstrap cookie, errors, endpoints
│   ├── test_ui_size.cpp           automatic scaling policy (IWS_UI/ui_size/UI_SIZE_SCALING.md)
│   └── test_compute.cpp           compute protocol, WorkerHost, ComputePool against the real host
├── ui/
│   ├── test_theme.cpp             INV §4 tokens, style mapping, layout scale + fonts, layout constants, 29 icons
│   ├── test_widgets.cpp           Button kinds, Switch, Banner alert, Card/KV/badges/progress, RichText,
│   │                              SearchField typing, LogConsole, Dialog (Esc, busy, close button)
│   └── test_markdown.cpp          headings, code fences, quotes, lists, GFM tables, HTML dropped, links
└── shell/
    └── test_shell.cpp             INV §1–§2: token parsing, auth screen, sign-in against the mock backend,
                                   reasoning default, every view renders, Use Offline, composer send
```

## Targets and labels

| Target | Links | Label | Covers |
|---|---|---|---|
| `iws_ui_core_tests` | `iws_ui_core_lib` | `core` | no ImGui: core, net, API client and parsers, `ui_size` policy |
| `iws_ui_compute_tests` | `iws_ui_management_lib` + `iws_ui_compute_host_lib` | `core` | compute protocol v1, `WorkerHost`, `ComputePool` starting the real `iws_ui_compute` |
| `iws_ui_tests` | `iws_ui_widgets_lib` + `iws_imgui_null` | `ui` | theme, widgets, markdown on the null backend |
| `iws_ui_shell_tests` | `iws_ui_shell_lib` + `iws_imgui_null` + registry/arsenals | `ui` | shell state, views and actions with `MockHttpServer` |
| CTest `iws_ui_smoke` | `iws_ui_core` (real SDL3+GL3 window) | `slow` | `--smoke-test`; skipped when `IWS_UI_HEADLESS_CI=1` |

`iws_ui_shell_tests` also links `iws_imgui_sdl3_gl3` because `iws_ui_widgets_lib` contains
`platform/window.cpp`, which references the GL/SDL backends even though the tests never open a window.

## Running

```powershell
cd "IWS_UI"
.\build.ps1 -Preset win-msvc-debug -Test              # configure + build + all CTest tests

# run one executable directly and filter by test name
.\build\win-msvc-debug\bin\iws_ui_tests.exe --filter widgets.
.\build\win-msvc-debug\bin\iws_ui_shell_tests.exe --list
```

Headless CI (no GPU/display): set `IWS_UI_HEADLESS_CI=1` to skip the `iws_ui_smoke` test.

## How a headless UI test is written

```cpp
#include "ui_driver.h"
#include "iws_test.h"
#include "iws_ui/widgets/buttons.h"

IWS_TEST(widgets, example) {
  iws_test::UiDriver driver;            // ImGui context + imgui_impl_null + theme::apply(1.0)
  bool clicked = false;
  const auto draw = [&]() {
    ImGui::Begin("host");
    if (iws::ui::widgets::Button("Send message")) clicked = true;
    ImGui::End();
  };
  driver.frames(2, draw);               // establishes window + probe rects
  IWS_CHECK(driver.exists("Send message"));
  driver.click("Send message", draw);   // hover frame, press frame, release frame
  IWS_CHECK(clicked);
}
```

- `UiDriver::frame(draw)` clears the probe registry, runs `draw()` between `ImGui::NewFrame()` and
  `ImGui::Render()` (display size 1920×1080), so `driver.find(label)` always reflects the last frame.
- Widgets register themselves through `IWS_PROBE(label, rect, kind)` (TECH 10.3); the label is the accessible
  name of INV/ARS (button text, switch label, search hint, icon-button tooltip).
- `MockHttpServer` binds `127.0.0.1:0` (OS-assigned port), matches `METHOD` + exact path (or a path ending in `*`
  for a prefix match) and records every request (`method`, `path`, `body`, headers). Use it for anything that
  talks to the Rust API; the API client refuses non-loopback URLs (TECH §8.1).

## State

81 test cases: `iws_ui_core_tests` 42 (`ui_size.*` 11), `iws_ui_compute_tests` 5, `iws_ui_tests` 27,
`iws_ui_shell_tests` 7, plus the GL smoke test. All pass in `win-msvc-debug` and `win-msvc-release`.

`iws_ui_compute_tests` spawns the real `iws_ui_compute` executable (via the `IWS_COMPUTE_HOST_PATH`
compile definition) so the pool, the handshake and the `markdown.parse` round trip are covered end to end.

Still open from PLAN §12: the numbered INV §5 acceptance scenarios (`inv5_<n>_*`, the React `App.test.tsx`
1–23 list), `WorkspacePanels.test.tsx` cases, and per-arsenal tests (`ui_tests/arsenal/`).
