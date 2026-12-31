# `arsenal_ui` — setup note (2026-12-29/30)

This note explains how the per-arsenal, arsenal-specific UI wedges are organised now that the IWS UI is a
pure C++20 (Dear ImGui + SDL3) code base, and what was created in the first reconstruction pass.

## 1. What the two UI layers are

| Layer | Where | Purpose |
|---|---|---|
| `ui_core` | `IWS_UI/ui_core` | Essential, reusable UI functionality for **any** program that wants the IWS look: core (JSON, logging, jobs, settings), HTTP client, IWS API client, platform (SDL3 window/clipboard/paths), theme (tokens, fonts, vector icons), base widgets, markdown, compute supervision and the compute host framework. Nothing in here is arsenal- or IWS-shell-specific. |
| `iws_ui` | `IWS_UI/iws_ui` | The IWS customization built on `ui_core`: shell views, the `iws_ui_core` UI process executable, the IWS compute worker. |
| `arsenal_ui/<arsenal>` | `IWS_UI/arsenal_ui` | One folder per arsenal: only the **wedge** that is specific to that arsenal: its windows, tabs, canvases, backend adapters. Depends on `ui_core`, never on the shell (`iws_ui/src/shell/**`). |

Rule of placement (TECH §10.1–§10.2):

1. Official Dear ImGui widget if it can express the behaviour (styled through `iws::theme`).
2. Custom widget needed by the shell or by ≥ 2 arsenals → `ui_core/include/iws_ui/widgets`.
3. Custom widget needed by exactly one arsenal → `arsenal_ui/<arsenal>/src/widgets`.
4. When a second arsenal needs an arsenal-local widget, **promote** it into `iws_ui`, never copy it.

## 2. Folders created

```text
arsenal_ui/
├── README.md                 contract, template, index (existing)
├── ARSENAL_UI_SETUP_NOTE.md  this note
├── CMakeLists.txt            add_subdirectory(<folder>) for each module
└── <arsenal>/
    ├── README.md             scope (ARS §n), backend pattern, status  (pre-existing)
    ├── CMakeLists.txt        iws_add_arsenal_ui(ID ... FOLDER ... SOURCES src/module.cpp)
    └── src/module.cpp        descriptor + create() returning ArsenalModule
```

Modules present (all 23 arsenal folders, 2026-12-30; the first 14 have a UI today, PLAN §10):

| Folder | Module id | Descriptor title | Capability id |
|---|---|---|---|
| `OCR_module_arsenal` | `ocr_module_arsenal` | OCR | `arsenal_ocr` |
| `news_monitor` | `news_monitor` | News Monitor | `arsenal_news_monitor` |
| `knowledge_graph` | `knowledge_graph` | Knowledge Graph | `arsenal_knowledge_graph` |
| `recursive_improvement` | `recursive_improvement` | Recursive Improvement | `arsenal_recursive_improvement` |
| `multi_agent_constract` | `multi_agent_constract` | Multi-Agent Construct | `arsenal_multi_agent_construct` |
| `x301_arsenal` | `x301_arsenal` | X301 | – |
| `chip_manufacture_arsenal` | `chip_manufacture_arsenal` | Chip Manufacture | – |
| `FFR_arsenal` | `ffr_arsenal` | FFR | – |
| `cyber_security` | `cyber_security` | Cyber Security | – |
| `medical_arsenal` | `medical_arsenal` | Medical Arsenal | – |
| `research_arsenal` | `research_arsenal` | Research Workspace | – |
| `chip_design` | `chip_design` | EDA Core 2 Studio | – |
| `financial_futures_arsenal` | `financial_futures_arsenal` | Meridian Research Terminal | – |
| `ZDR_arsenal` | `zdr_arsenal` | ZDR | – |
| `humanoit_arsenal` | `humanoit_arsenal` | Humanoit | – |
| `audio_to_text_arsenal` | `audio_to_text_arsenal` | Audio to Text | – |
| `code_graph` | `code_graph` | Code Graph | – |
| `earth_visual` | `earth_visual` | Earth Visual | – |
| `IWS_Agent_Advanced_Tools` | `iws_agent_advanced_tools` | Agent Advanced Tools | – |
| `kali_arsenal` | `kali_arsenal` | Kali | – |
| `Sherpa_TTS_STT` | `sherpa_tts_stt` | Sherpa TTS/STT | – |
| `SecondGen_AI_arsenal` | `secondgen_ai_arsenal` | SecondGen AI | – |
| `skill_arsenal` | `skill_arsenal` | Skill | `arsenal_skill` |

The first 14 rows are the UI arsenals of PLAN §10; the remaining 9 are scaffolds for arsenal folders that
have no UI today (ARS §14). `README.md` repeats the split in the index table.

Each folder currently contains a single `src/module.cpp` that returns a `GenericArsenalModule`
(`iws_ui/arsenal/arsenal_module.h`): it shows the arsenal title, folder, ARS summary and the backend pattern
the module will use, and never crashes when the backend is missing. Replacing it with the real views of
PLAN Phase 6 only means replacing the body of `create()`; the registration, the shell host and the standalone
app target stay the same.

## 3. How a module is registered and hosted

`cmake/IwsArsenal.cmake` provides `iws_add_arsenal_ui(...)`:

```cmake
iws_add_arsenal_ui(
  ID       x301_arsenal         # library iws_arsenal_x301_arsenal + option IWS_UI_ARSENAL_X301_ARSENAL
  FOLDER   x301_arsenal         # folder under arsenal_ui/ when the module id differs from the folder name
  FACTORY  iws::ui::arsenal::x301_arsenal::create   # default: <module id>::create
  SOURCES  src/module.cpp ...
  TESTS    tests/...            # optional
  STANDALONE ON                 # also build iws_arsenal_<id>_app  (linked to src/app/standalone_main.cpp)
  SQLITE   OFF)                 # link winsqlite3 / SQLite3 for read-only arsenal databases
```

- The function creates the static library, applies the IWS compile options, links `iws_ui_arsenal_api`,
  adds the module to the global `IWS_ARSENAL_REGISTRATIONS_LIST` property and, with `STANDALONE ON`, builds the
  standalone app.
- `iws_generate_arsenal_registry()` writes `build/<preset>/generated/arsenal_registry.cpp` with
  `iws::ui::registered_arsenals()`. No static initialisers are used (the linker drops them for static libraries).
- The shell looks a module up by id with `iws::ui::find_arsenal(id)`, creates it lazily on first open
  (`Shell::arsenal_module_for`), calls `on_attach(context)` once and keeps it alive for the session.
- In the shell, the Arsenal view opens the module when a matching folder exists, otherwise it falls back to the
  generic `CapabilityWorkbench` (INV §2.4).

## 4. What a real module must implement (TECH §11.1)

```cpp
class ArsenalModule {
  const ArsenalDescriptor& descriptor() const;
  void on_attach(ArsenalContext& ctx);   // services: jobs, settings, timers, fonts, iws_api, repo_root
  void draw(ImVec2 available);           // all UI code, UI thread only
  void draw_menu();                      // optional menu items
  void on_file_drop(const std::filesystem::path&);
  bool can_close();                      // false while jobs run
  void on_detach();                      // cancel jobs, kill processes, free textures
};
```

Backend access follows TECH §11.4 only: **A** IWS capability API, **B** arsenal loopback HTTP, **C** native C ABI
DLL through `SDL_LoadObject`, **D** JSON-lines bridge process (adapter lives in the arsenal, approval-gated),
**E** result files. The C++ UI never imports or embeds Python.

## 5. Building

```powershell
cd "IWS_UI"
.\build.ps1 -Preset win-msvc-debug -Test
```

Turn one module off with `-DIWS_UI_ARSENAL_<ID>=OFF` (e.g. `-DIWS_UI_ARSENAL_X301_ARSENAL=OFF`); turn all off
with `-DIWS_UI_BUILD_ARSENALS=OFF`.

## 6. Status

Skeleton done for all 23 modules (14 scheduled in PLAN Phase 6 plus 9 scaffolds for arsenals without a UI
today); native views per PLAN Phase 6 (P6.1–P6.14) are still open — see the
`🟨` rows in `ui_documents/IWS_UI_RESTRUCTURE_PLAN.md` §12 and each module's `README.md`.
