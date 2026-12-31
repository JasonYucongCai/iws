# `IWS_System/system_tests` — system-level tests of the IWS runtime and UI start

These tests exercise the repository's real executables and deployment artefacts from the outside:
the Rust `iws-system` CLI (`validate`, `doctor`, `init`, `serve`), the loopback HTTP API, the
generated runtime snapshots, the native C++ UI process `iws_ui_core` binary and its compute host
`iws_ui_compute`. They are based on the behaviours
and validations recorded in `Auto_Work/Auto_work_log.md` and its history files
(`Auto_Work/Assets/*Auto_work_log History.md`).

They complement, not replace, the crate unit tests (`cargo test -p ...`) and the C++ UI tests in
`IWS_UI/ui_tests` (`iws_ui_core_tests`, `iws_ui_compute_tests`, `iws_ui_tests`, `iws_ui_shell_tests`).

Python 3.9+ standard library only (`unittest`); no third-party packages.

## Running

```powershell
python IWS_System\system_tests\run_tests.py              # all tests, verbose
python IWS_System\system_tests\run_tests.py launcher     # only test_*launcher*.py
```

or with the standard `unittest` discovery:

```powershell
python -m unittest discover -s IWS_System\system_tests -t IWS_System\system_tests -v
```

### Environment switches

| Variable | Effect |
|---|---|
| `IWS_SYSTEM_EXECUTABLE` | path of the `iws-system` CLI (default: `target/release`, then `target/debug`) |
| `IWS_UI_EXECUTABLE` | path of `iws_ui_core` (default: `IWS_UI/build/<preset>/bin/iws_ui_core.exe`) |
| `IWS_UI_COMPUTE` | path of the compute host `iws_ui_compute` (default: next to `iws_ui_core`) |
| `IWS_SYSTEM_SKIP_SERVE_TESTS=1` | skip tests that launch `iws-system serve` (launcher `--verify`, service e2e) |
| `IWS_UI_HEADLESS_CI=1` | skip tests that need an OpenGL context (smoke test, screenshots) |

When an executable has not been built, the tests that need it are **skipped** with a clear message
instead of failing; the remaining tests still run. Runtime snapshots written by `serve` are
skipped on a clean checkout for the same reason.

## Files

| File | Covers |
|---|---|
| `system_cli.py` | shared harness: executable lookup (`find_ui_executable`, `find_compute_executable`), `run_system`/`run_ui`/`run_compute`, launch-link and HTTP helpers, `isolated_deployment`, `start_service` |
| `test_system_cli.py` | `validate`/`doctor` read-only inspection, failure modes, `--version`, `init` (four manifests, IPP declaration, profile, resources, runtime directories), overwrite refusal, validate of a generated profile |
| `test_system_assets.py` | offline profile structure, agent manifests (`max_child_tasks == 0`), `ipp.agents.json`, prompt files, family source folders, `ipp.node.json` (IPP 0.3.1), `system.env.json` ranges and token shape, `serve` snapshots (`active_profile.json`, `active_node.json`, `active_agents.json`, `connection.json`), UI layout (`IWS_UI` root with `ui_core` core, `iws_ui`/`arsenal_ui` customizations, `ui_tests`, `ui_documents`, `ui_size`; archived React shell; no `imgui.ini` residue) |
| `test_launcher.py` | `IWS_System/system_start/start.py`: launch-link parsing, command builders, health timeout, `--help`, `--check`, `--dry-run`, and `--verify` against an isolated deployment (starts the backend, confirms health, stops it) |
| `test_ui_binary.py` | `iws_ui_core` CLI surface (including `--scale`, `--compute`, `--no-compute`), GL smoke test (`--smoke-test`), PNG screenshots (`--screenshot`, `--view`), layout scale effect on the rendered frame, `iws_ui_compute --list` |
| `test_service_e2e.py` | isolated `iws-system serve`: launch link output, `/api/v1/health`, protected `/api/v1/runtime`, one-time `POST /api/v1/auth/bootstrap` cookie, authenticated runtime (four channels, deterministic offline model) |

## Isolation guarantees

- Nothing writes to the real workspace databases: `isolated_deployment()` copies the profile, the
  IPP Agentic supplement and the agent instruction files into a temporary directory, rewrites the
  server port to a free loopback port and points every agent `workspace_root` at the temporary
  workspace.
- The launcher `--verify` and `serve` sessions always stop their child process (`terminate`, then
  `kill` after a timeout) and delete the temporary directory.
- Tests that read the real workspace only read (`validate`, `doctor`, JSON/TOML files, SQLite files
  via the executables).
- Ports are always OS-assigned, so a running IWS instance on `127.0.0.1:8787` does not conflict.

## Adding a test

1. Put shared steps in `system_cli.py` (a helper that raises `unittest.SkipTest` when an executable
   is missing, in the style of `require_system_executable`).
2. Create `test_<area>.py`; `run_tests.py` picks it up automatically.
3. Prefer assertions on observable contracts (exit codes, exact messages, HTTP status/JSON, file
   presence) over implementation details. For error text from other platforms, assert invariant
   fragments rather than whole sentences.
4. Never print credentials or token values; check only the pattern or presence.
