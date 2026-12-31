# `_source` — vendored upstream sources (READ-ONLY)

> **Rule for every agent and contributor:** do **not** create, edit, delete, reformat, patch,
> `git checkout`, `git pull`, or build *inside* any folder below `_source/`.
> These folders are unmodified upstream Git clones. Only the human operator updates them
> (see [§5 Updating a dependency](#5-updating-a-dependency-operator-only)).
>
> This file replaces the former `do not change files in this folder.md`.

The IWS C++ UI (`ui_core/`, `iws_ui/`, `arsenal_ui/`) uses these sources **by reference**.
CMake reads them from here and writes all generated files and objects to the build tree
(`build/...`), so the clones stay byte-for-byte clean.

## 1. Inventory

| Folder | Upstream | Checked-out commit (2026-12-30) | Version | License | Role in IWS UI |
|---|---|---|---|---|---|
| `imgui/` | <https://github.com/ocornut/imgui> | `34e18a4b854a19f7fe8bb4e1185d3e332ab0950f` (`master`) | 1.93.2 WIP (`v1.93.1-86`) | MIT (`imgui/LICENSE.txt`) | GUI library: core + `backends/imgui_impl_sdl3.*` + `backends/imgui_impl_opengl3.*` + `misc/cpp/imgui_stdlib.*` |
| `sdl/` | <https://github.com/libsdl-org/SDL> | `f03f80ae8e0f86bb788e3cf92095c322c2da9bd9` (`main`) | 3.5.3 dev (`preview-3.5.2-191`) | zlib (`sdl/LICENSE.txt`) | Platform layer: window, OpenGL context, input, clipboard, DPI, file dialogs, threads |
| `glfw/` | <https://github.com/glfw/glfw> | `92dcf4ce74f2e2554a98fea09be7c705c17daa5a` (`master`) | 3.6 dev (`3.5.1-1`) | zlib/libpng (`glfw/LICENSE.md`) | **Not linked.** Kept only as a reference/fallback. SDL3 is the chosen platform layer. |

Re-check the commit with `git -C <folder> --no-pager log -1 --format=%H`. Record any change in this table and in
`ui_documents/IWS_UI_TECHNICAL_SPECIFICATION.md` §3.

## 2. How the build consumes these sources

| Source | How it is used | Built as |
|---|---|---|
| `imgui/*.cpp` (`imgui.cpp`, `imgui_draw.cpp`, `imgui_tables.cpp`, `imgui_widgets.cpp`, `imgui_demo.cpp`) | listed directly in `ui_core/cmake/IwsThirdParty.cmake` | static library target `iws_imgui_core` |
| `imgui/backends/imgui_impl_sdl3.cpp`, `imgui_impl_opengl3.cpp` | same | static library `iws_imgui_sdl3_gl3` (links `iws_imgui_core` + `SDL3::SDL3-static`) |
| `imgui/backends/imgui_impl_null.cpp` | same | static library `iws_imgui_null` (headless tests only) |
| `imgui/misc/cpp/imgui_stdlib.cpp` | same | part of `iws_imgui_core` (`ImGui::InputText` with `std::string`) |
| `imgui/misc/fonts/*.ttf` | copied to `build/.../assets/fonts` at build time, used only as fallback fonts | data |
| `sdl/` | `add_subdirectory(_source/sdl ${CMAKE_BINARY_DIR}/_deps/sdl EXCLUDE_FROM_ALL)` with `SDL_STATIC=ON`, `SDL_SHARED=OFF`, `SDL_TEST_LIBRARY=OFF`, `SDL_TESTS=OFF`, `SDL_EXAMPLES=OFF`, `SDL_INSTALL=OFF` | `SDL3::SDL3-static` |
| `glfw/` | not used | — |

IWS compile-time settings for Dear ImGui are injected **without** editing `imgui/imconfig.h`:
`IMGUI_USER_CONFIG="iws_ui/iws_imconfig.h"` is defined PUBLIC on the `iws_imgui_core` target, and that header lives in
`ui_core/include/iws_ui/iws_imconfig.h`.

Never compile an ImGui `.cpp` file in more than one target that ends up in the same executable.
Executables link `iws_imgui_sdl3_gl3` (or `iws_imgui_null` for tests); they never list ImGui sources themselves.

## 3. Rules

1. **No edits.** If an upstream bug blocks you, work around it in IWS code (for example in
   `iws_ui/src/platform` or `iws_ui/src/render`). Document the workaround in the technical specification.
2. **No in-source builds.** Never run `cmake`, `make`, `msbuild`, or `build_win.bat` with a working directory
   inside `_source/`. Upstream examples are reference reading only.
3. **No new folders from agents.** A new third-party dependency (for example ImPlot, md4c, FreeType) needs
   operator approval. The operator then clones it into `_source/<name>` and adds a row to §1.
4. **Licenses travel with binaries.** The packaging step copies `imgui/LICENSE.txt` and `sdl/LICENSE.txt`
   into `THIRD_PARTY_NOTICES.md` in the distribution folder.
5. **Verification.** Before finishing any task, check that the clones are clean:

   ```powershell
   foreach ($d in 'imgui','sdl','glfw') { git -C "IWS_UI\_source\$d" status --porcelain }
   ```

   The command must print nothing.
6. **Git tracking.** Each folder is a nested git clone. The outer IWS repository must not commit them as
   accidental gitlinks/embedded repositories. The operator chooses one of: add them as proper submodules,
   or ignore `IWS_UI/_source/*/` (keeping this README tracked) and record the pinned commits in §1
   (restructure plan item G-8).

## 4. Recommended pins (operator decision)

The current checkouts are development heads. For reproducible builds the operator should pin:

| Folder | Recommended ref | Why |
|---|---|---|
| `imgui/` | `docking` branch (tag `v1.93.1-docking`, already present in the local clone as `origin/docking`) | Enables `ImGui::DockSpace` and saved panel layouts for the workbench-style shell. The shell compiles with or without docking (`IMGUI_HAS_DOCK` is detected at compile time). |
| `sdl/` | `release-3.4.22` (latest stable tag in the local clone) | `main` is the 3.5 development series. Even minor numbers are stable SDL releases. |
| `glfw/` | no change | Not built. |

## 5. Updating a dependency (operator only)

```powershell
cd "IWS_UI\_source\imgui"
git fetch --tags origin
git checkout v1.93.1-docking        # or another reviewed ref
cd ..\sdl
git fetch --tags origin
git checkout release-3.4.22
```

Then, from `IWS_UI\`:

1. Run `.\build.ps1 -Preset win-msvc-debug -Clean -Test` and `.\build.ps1 -Preset win-msvc-release -Clean` (TECH §5.6, §12.5).
2. Update the commit, version, and date columns in §1.
3. Read the upstream changelogs (`imgui/docs/CHANGELOG.txt`, `sdl/WhatsNew.txt`) for API breaks.
   Dear ImGui marks breaking changes under "Breaking Changes".
