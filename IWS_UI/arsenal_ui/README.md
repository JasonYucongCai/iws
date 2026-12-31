# `arsenal_ui` — native UI modules of the arsenals

One folder per arsenal folder in `IWS_Aresenal` — a native UI where one exists, otherwise a scaffold
placeholder. Each folder becomes a static library `iws_arsenal_<id>` that the shell (`IWS_UI/iws_ui`)
hosts in its Arsenal view, plus an optional standalone app `iws_arsenal_<id>_app` that replaces
the arsenal's own `start.py ui` (TECH §11.6).

Binding rules: TECH §10 (widgets) and §11 (module architecture). Work order: PLAN §10 (Phase 6).

## Module contract (summary of TECH §11)

- **Id** = arsenal folder name in lower case (`FFR_arsenal` → `ffr_arsenal`). Namespace `iws::ui::arsenal::<id>`.
- Implements `iws::ui::ArsenalModule` (`descriptor`, `on_attach`, `draw`, optional `draw_menu`, `on_file_drop`,
  `can_close`, `on_detach`) and exposes `std::unique_ptr<ArsenalModule> create()`.
- Gets all services through `ArsenalContext` (jobs, settings section, timers, processes, dialogs, fonts,
  optional IWS API, repo root, `attach_to_chat`). No globals, no own threads outside `JobQueue`/`ProcessRunner`.
- `on_attach` starts nothing heavy; `on_detach` cancels jobs, kills child processes and frees textures.
- Talks to its backend only through the patterns of TECH §11.4:
  **A** IWS capability API · **B** arsenal loopback HTTP · **C** native C ABI DLL via `SDL_LoadObject` ·
  **D** JSON-lines bridge process (adapter lives in the arsenal, approval-gated, PLAN §2.3) · **E** result files.
- Never imports/embeds Python, never includes `iws_ui/src/shell/**` or another arsenal's `src/`.
- Missing backend (DLL not built, service not running, bridge not installed) → a clear Banner with the command
  to fix it; the module must still open.

## Folder template

```text
arsenal_ui/<Arsenal_folder>/
├── README.md            scope, sources (ARS §n), views, widgets, backend, tests, status   (keep current)
├── CMakeLists.txt       iws_add_arsenal_ui(ID <id> FACTORY ... SOURCES ... TESTS ... STANDALONE ON)
├── src/
│   ├── module.cpp       descriptor + create() + top-level draw (tabs/windows)
│   ├── views/           one file per window/tab of the source UI
│   ├── widgets/         arsenal-local widgets only (TECH §10.2, §10.6)
│   └── backend/         typed wrappers: DLL (C), HTTP client calls (B), bridge methods (D), file parsers (E)
└── tests/
    └── <id>_tests.cpp   headless UI tests (iws_imgui_null) + parser/backend tests with fixtures
```

Register the folder in `arsenal_ui/CMakeLists.txt` with `add_subdirectory(<Arsenal_folder>)` guarded by
`IWS_UI_ARSENAL_<ID>` (default ON once the module builds).

## Widgets

Use official ImGui widgets first, then shared IWS widgets (`ui_core/include/iws_ui/widgets`, TECH §10.4:
`Plot2D`, `GraphCanvas`, `MeshViewer3D`, `ImageView`, `LogConsole`, `ProcessPanel`, `MetricCard`, `MarkdownView` …).
Only behaviour unique to one arsenal goes into `src/widgets/` here. A widget needed by a second arsenal is
promoted to `iws_ui` (never copied).

## Index

| Folder | Module id | ARS | Patterns | PLAN | Size | Status |
|---|---|---|---|---|---|---|
| [OCR_module_arsenal](./OCR_module_arsenal/README.md) | `ocr_module_arsenal` | INV §2.3–§2.4 | A | P6.1 | S | ⬜ |
| [news_monitor](./news_monitor/README.md) | `news_monitor` | §10 | A, B | P6.2 | M | ⬜ |
| [knowledge_graph](./knowledge_graph/README.md) | `knowledge_graph` | §9 | A (B) | P6.3 | M | ⬜ |
| [recursive_improvement](./recursive_improvement/README.md) | `recursive_improvement` | §12 | A, B | P6.4 | S–M | ⬜ |
| [multi_agent_constract](./multi_agent_constract/README.md) | `multi_agent_constract` | §11 | A, B | P6.5 | S–M | ⬜ |
| [x301_arsenal](./x301_arsenal/README.md) | `x301_arsenal` | §4 | E + processes | P6.6 | L | ⬜ |
| [chip_manufacture_arsenal](./chip_manufacture_arsenal/README.md) | `chip_manufacture_arsenal` | §2 | D, E | P6.7 | M | ⬜ |
| [FFR_arsenal](./FFR_arsenal/README.md) | `ffr_arsenal` | §3 | E, D | P6.8 | M–L | ⬜ |
| [cyber_security](./cyber_security/README.md) | `cyber_security` | §5 | C, D | P6.9 | L | ⬜ |
| [medical_arsenal](./medical_arsenal/README.md) | `medical_arsenal` | §6 | B (C) | P6.10 | L | ⬜ |
| [research_arsenal](./research_arsenal/README.md) | `research_arsenal` | §8 | D, SQLite ro | P6.11 | XL | ⬜ |
| [chip_design](./chip_design/README.md) | `chip_design` | §1 | C, D | P6.12 | XL | ⬜ |
| [financial_futures_arsenal](./financial_futures_arsenal/README.md) | `financial_futures_arsenal` | §7 | B, SQLite ro | P6.13 | XL | ⬜ |
| [ZDR_arsenal](./ZDR_arsenal/README.md) | `zdr_arsenal` | §13 | E | P6.14 | S | ⬜ |
| [humanoit_arsenal](./humanoit_arsenal/README.md) | `humanoit_arsenal` | — | — | — | — | ⬜ scaffold |
| [audio_to_text_arsenal](./audio_to_text_arsenal/README.md) | `audio_to_text_arsenal` | — | — | — | S | ⬜ scaffold |
| [code_graph](./code_graph/README.md) | `code_graph` | — | — | — | S | ⬜ scaffold |
| [earth_visual](./earth_visual/README.md) | `earth_visual` | — | — | — | S | ⬜ scaffold |
| [IWS_Agent_Advanced_Tools](./IWS_Agent_Advanced_Tools/README.md) | `iws_agent_advanced_tools` | — | — | — | — | ⬜ scaffold |
| [kali_arsenal](./kali_arsenal/README.md) | `kali_arsenal` | — | — | — | S | ⬜ scaffold |
| [Sherpa_TTS_STT](./Sherpa_TTS_STT/README.md) | `sherpa_tts_stt` | — | — | — | S | ⬜ scaffold |
| [SecondGen_AI_arsenal](./SecondGen_AI_arsenal/README.md) | `secondgen_ai_arsenal` | — | — | — | S–M | ⬜ scaffold |
| [skill_arsenal](./skill_arsenal/README.md) | `skill_arsenal` | — | — | — | S | ⬜ scaffold |

## Scaffolded modules (no native UI today, ARS §14)

These nine arsenals have a folder and a `GenericArsenalModule` placeholder so every arsenal folder in
`IWS_Aresenal` has a module slot and can be opened with `iws_ui_core --arsenal <id>`. None of them has a
native view yet; when one gets a UI, replace the placeholder body and update the row above, PLAN §10/§12 and
the arsenal's `ui_restructure.md`.

The shell's generic `CapabilityWorkbench` (INV §2.4) covers every capability that has no module.
`templet_arsenal` (the template), `_python_env` (environment register) and `IWS_Arsenal_IPP_coordination`
(coordination crate) are not arsenals and have no module folder. `medical_image` (whitelisted by the React
front end, no folder exists) waits for TECH §20.
