#!/usr/bin/env python3
"""IWS_System/system_start/start.py — one-button start of the Information Welfare System.

Starts the Rust `iws-system serve` backend for the selected deployment profile, waits for the
fresh one-time launch link it prints and for `/api/v1/health`, then opens the native C++ IWS UI
(`IWS_UI`) signed in with that link. Closing the UI window stops the backend again.

Usage:
    python IWS_System\\system_start\\start.py            # start backend + C++ UI
    python IWS_System\\system_start\\start.py --no-ui    # backend only (same as `iws-system serve`)
    python IWS_System\\system_start\\start.py --build    # build both executables first
    python IWS_System\\system_start\\start.py --check    # verify prerequisites and exit
    python IWS_System\\system_start\\start.py --verify   # start the backend, check health, stop
    python IWS_System\\system_start\\start.py --dry-run  # print the commands without running them

Python 3.9+ standard library only. Executable lookup can be overridden with IWS_SYSTEM_EXECUTABLE
and IWS_UI_EXECUTABLE; `--config` selects a different deployment profile (default: the offline
profile in IWS_System/runtime/profiles).
"""

from __future__ import annotations

import argparse
import json
import os
import shlex
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Optional

REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_CONFIG = "IWS_System/runtime/profiles/deployment.offline.toml"
LAUNCH_PREFIX = "IWS local interface: "
HEALTH_PATH = "/api/v1/health"


# ---------------------------------------------------------------------------
# Executable and profile discovery
# ---------------------------------------------------------------------------
def exe_suffix() -> str:
    """`.exe` on Windows, empty elsewhere."""
    return ".exe" if os.name == "nt" else ""


def default_ui_preset() -> str:
    """Release CMake preset of the current platform."""
    if os.name == "nt":
        return "win-msvc-release"
    if sys.platform == "darwin":
        return "macos-clang-release"
    return "linux-gcc-release"


def ui_presets() -> list[str]:
    """Presets searched for an already built iws_ui_core executable, best first."""
    if os.name == "nt":
        return ["win-msvc-release", "win-msvc-debug"]
    if sys.platform == "darwin":
        return ["macos-clang-release", "macos-clang-debug"]
    return ["linux-gcc-release", "linux-gcc-debug", "linux-clang-debug"]


def find_system_executable(root: Path = REPO_ROOT) -> Optional[Path]:
    """Locates the Rust `iws-system` CLI executable."""
    override = os.environ.get("IWS_SYSTEM_EXECUTABLE")
    if override:
        candidate = Path(override).expanduser()
        if candidate.is_file():
            return candidate
    for build in ("release", "debug"):
        candidate = root / "target" / build / ("iws-system" + exe_suffix())
        if candidate.is_file():
            return candidate
    return None


def find_ui_executable(root: Path = REPO_ROOT, preset: Optional[str] = None) -> Optional[Path]:
    """Locates the native C++ UI process executable (`iws_ui_core`, built by `IWS_UI`)."""
    override = os.environ.get("IWS_UI_EXECUTABLE")
    if override:
        candidate = Path(override).expanduser()
        if candidate.is_file():
            return candidate
    presets = [preset] if preset else ui_presets()
    for name in presets:
        candidate = root / "IWS_UI" / "build" / name / "bin" / ("iws_ui_core" + exe_suffix())
        if candidate.is_file():
            return candidate
    return None


def find_compute_executable(ui_executable: Path) -> Optional[Path]:
    """Locates the compute host (`iws_ui_compute`) that sits next to the UI executable."""
    override = os.environ.get("IWS_UI_COMPUTE")
    if override:
        candidate = Path(override).expanduser()
        if candidate.is_file():
            return candidate
    candidate = ui_executable.parent / ("iws_ui_compute" + exe_suffix())
    return candidate if candidate.is_file() else None


def resolve_config(value: str, root: Path = REPO_ROOT) -> Path:
    """Resolves `--config`: an absolute path, a path relative to the cwd, or the repo root."""
    path = Path(value).expanduser()
    if path.is_absolute():
        return path
    if path.exists():
        return path.resolve()
    return root / path


# ---------------------------------------------------------------------------
# `serve` launch link helpers
# ---------------------------------------------------------------------------
def parse_launch_url(line: str) -> Optional[str]:
    """Extracts the launch link from a `serve` output line; None for any other line."""
    text = line.strip()
    if not text.startswith(LAUNCH_PREFIX):
        return None
    url = text[len(LAUNCH_PREFIX):].strip()
    if "://" not in url or "#token=" not in url:
        return None
    return url


def origin_of(launch_url: str) -> str:
    """`http://127.0.0.1:8787/#token=...` -> `http://127.0.0.1:8787`."""
    return launch_url.split("#", 1)[0].rstrip("/")


def token_of(launch_url: str) -> str:
    """`http://127.0.0.1:8787/#token=...` -> the token value."""
    marker = "#token="
    index = launch_url.find(marker)
    if index < 0:
        return ""
    token = launch_url[index + len(marker):]
    amp = token.find("&")
    return token[:amp] if amp >= 0 else token


# ---------------------------------------------------------------------------
# Command builders
# ---------------------------------------------------------------------------
def system_command(executable: Path, config: Path | str) -> list[str]:
    """`iws-system --config <profile> serve`."""
    return [str(executable), "--config", str(config), "serve"]


def ui_command(executable: Path, origin: str, launch_url: str,
               view: Optional[str] = None, arsenal: Optional[str] = None,
               compute: Optional[Path] = None) -> list[str]:
    """`iws_ui_core --api <origin> --launch-url <link> [--view <name>] [--arsenal <id>]
    [--compute <iws_ui_compute>]`."""
    command = [str(executable), "--api", origin, "--launch-url", launch_url]
    if view:
        command += ["--view", view]
    if arsenal:
        command += ["--arsenal", arsenal]
    if compute:
        command += ["--compute", str(compute)]
    return command


def wait_for_health(origin: str, timeout: float = 30.0,
                    process: Optional[subprocess.Popen] = None) -> bool:
    """Polls `<origin>/api/v1/health` until the service reports `status: ready`."""
    deadline = time.monotonic() + timeout
    url = origin.rstrip("/") + HEALTH_PATH
    while time.monotonic() < deadline:
        if process is not None and process.poll() is not None:
            return False
        try:
            with urllib.request.urlopen(url, timeout=2) as response:
                payload = json.loads(response.read().decode("utf-8"))
            if payload.get("status") == "ready":
                return True
        except (urllib.error.URLError, OSError, ValueError):
            pass
        time.sleep(0.15)
    return False


# ---------------------------------------------------------------------------
# Build helpers
# ---------------------------------------------------------------------------
def build_system(root: Path = REPO_ROOT, release: bool = False) -> int:
    """Builds the Rust `iws-system` CLI (`cargo build -p iws-system --locked --offline`)."""
    command = ["cargo", "build", "-p", "iws-system", "--locked", "--offline"]
    if release:
        command.append("--release")
    print("Building iws-system: " + shlex.join(command), flush=True)
    try:
        return subprocess.call(command, cwd=str(root))
    except OSError as error:
        print(f"Cannot run cargo: {error}", file=sys.stderr)
        return 1


def build_ui(root: Path = REPO_ROOT, preset: str = None) -> int:
    """Builds the C++ UI (`iws_ui_core` + `iws_ui_compute`) through `IWS_UI/build.ps1` or
    `build.sh` (the default `all` target so the UI process and its compute host are both built)."""
    preset = preset or default_ui_preset()
    core = root / "IWS_UI"
    if os.name == "nt":
        script = core / "build.ps1"
        command = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(script),
                   "-Preset", preset]
    else:
        command = ["bash", str(core / "build.sh"), "--preset", preset]
    print("Building IWS UI (iws_ui_core, iws_ui_compute): " + shlex.join(command), flush=True)
    try:
        return subprocess.call(command, cwd=str(root))
    except OSError as error:
        print(f"Cannot run the UI build script: {error}", file=sys.stderr)
        return 1


# ---------------------------------------------------------------------------
# Child process handling
# ---------------------------------------------------------------------------
def stop_process(process: Optional[subprocess.Popen], timeout: float = 5.0) -> None:
    """Terminates a child process and waits for it, killing it when it does not stop."""
    if process is None or process.poll() is not None:
        return
    try:
        process.terminate()
    except OSError:
        pass
    try:
        process.wait(timeout=timeout)
        return
    except subprocess.TimeoutExpired:
        pass
    try:
        process.kill()
    except OSError:
        pass
    try:
        process.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        pass


class OutputPump(threading.Thread):
    """Echoes a child's stdout lines with a prefix and captures the first launch link."""

    def __init__(self, stream, prefix: str):
        super().__init__(daemon=True)
        self._stream = stream
        self._prefix = prefix
        self._event = threading.Event()
        self._lock = threading.Lock()
        self.launch_url: Optional[str] = None
        self.lines: list[str] = []

    def run(self) -> None:
        try:
            for raw in iter(self._stream.readline, ""):
                line = raw.rstrip("\r\n")
                with self._lock:
                    self.lines.append(line)
                if line:
                    print(f"[{self._prefix}] {line}", flush=True)
                if self.launch_url is None:
                    url = parse_launch_url(line)
                    if url is not None:
                        self.launch_url = url
                        self._event.set()
        except (OSError, ValueError):
            pass
        finally:
            self._event.set()  # wake the waiter when the stream ends (process exited)

    def wait_for_launch_url(self, timeout: float) -> bool:
        self._event.wait(timeout)
        return self.launch_url is not None

    def tail(self, count: int = 10) -> list[str]:
        with self._lock:
            return list(self.lines[-count:])


# ---------------------------------------------------------------------------
# Modes: --check, --dry-run, start
# ---------------------------------------------------------------------------
def run_capture(command: list[str], root: Path) -> subprocess.CompletedProcess:
    return subprocess.run(
        [str(part) for part in command],
        cwd=str(root),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=120,
    )


def run_check(root: Path, preset: str, config: Path) -> int:
    """Verifies executables and the deployment profile without starting anything."""
    print(f"IWS repository: {root}")
    ok = True

    system_exe = find_system_executable(root)
    if system_exe is None:
        print("[check] iws-system: MISSING (build it with --build or cargo build -p iws-system)")
        ok = False
    else:
        print(f"[check] iws-system: {system_exe}")
        version = run_capture([system_exe, "--version"], root)
        if version.returncode == 0:
            print(f"[check] iws-system version: {version.stdout.strip()}")
        else:
            print("[check] iws-system --version failed")
            ok = False

    ui_exe = find_ui_executable(root, preset)
    if ui_exe is None:
        print(f"[check] iws_ui_core: MISSING for preset {preset} (build it with --build)")
        ok = False
    else:
        print(f"[check] iws_ui_core: {ui_exe}")
        compute_exe = find_compute_executable(ui_exe)
        if compute_exe is None:
            print(f"[check] iws_ui_compute: MISSING next to {ui_exe.parent} "
                  f"(the UI falls back to in-process mode)")
        else:
            print(f"[check] iws_ui_compute: {compute_exe}")

    if not config.is_file():
        print(f"[check] deployment profile: MISSING ({config})")
        ok = False
    else:
        print(f"[check] deployment profile: {config}")
        if system_exe is not None:
            validated = run_capture([system_exe, "--config", config, "validate"], root)
            output = (validated.stdout + validated.stderr).strip()
            if output:
                print(output)
            if validated.returncode != 0:
                print("[check] deployment profile validation failed")
                ok = False

    print("[check] OK" if ok else "[check] prerequisites are incomplete")
    return 0 if ok else 1


def run_dry_run(root: Path, preset: str, config: Path, args: argparse.Namespace) -> int:
    """Prints the commands that would run, without executing them."""
    system_exe = find_system_executable(root)
    ui_exe = find_ui_executable(root, preset)
    print("IWS start plan (dry run):")
    if args.build:
        print("  build backend: cargo build -p iws-system --locked --offline")
        print(f"  build ui:      IWS_UI build preset {preset} (iws_ui_core, iws_ui_compute)")
    print("  backend: " + shlex.join(system_command(system_exe or Path("<iws-system>"), config)))
    if not args.no_ui:
        compute_exe = find_compute_executable(ui_exe) if ui_exe else None
        print("  ui:      " + shlex.join(
            ui_command(ui_exe or Path("<iws_ui_core>"), "<origin>", "<launch-url>", args.view,
                       args.arsenal, compute_exe)))
    print(f"  health:  <origin>{HEALTH_PATH}")
    return 0


def run_start(root: Path, preset: str, config: Path, args: argparse.Namespace) -> int:
    """Builds (optional), starts the backend, waits for readiness and starts the UI."""
    if args.build:
        if build_system(root) != 0:
            print("iws-system build failed. If Cargo reports a missing medical-image-graph package, "
                  "IWS_Aresenal/medical_image is absent; see README.md 'Current implementation status'.",
                  file=sys.stderr)
            return 1
        if not args.no_ui and build_ui(root, preset) != 0:
            print("IWS UI build failed.", file=sys.stderr)
            return 1

    system_exe = find_system_executable(root)
    if system_exe is None:
        print("iws-system executable not found. Build it with --build or "
              "`cargo build -p iws-system`, or set IWS_SYSTEM_EXECUTABLE.", file=sys.stderr)
        return 1
    if not config.is_file():
        print(f"Deployment profile not found: {config}", file=sys.stderr)
        return 1

    backend_command = system_command(system_exe, config)
    print("Starting IWS backend: " + shlex.join(backend_command), flush=True)
    try:
        backend = subprocess.Popen(
            backend_command,
            cwd=str(root),
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
            errors="replace",
            bufsize=1,
        )
    except OSError as error:
        print(f"Cannot start iws-system: {error}", file=sys.stderr)
        return 1

    pump = OutputPump(backend.stdout, "iws-system")
    pump.start()
    try:
        if not pump.wait_for_launch_url(args.startup_timeout):
            print(f"iws-system did not print the launch link within {args.startup_timeout:.0f} s.",
                  file=sys.stderr)
            for line in pump.tail():
                print(f"  {line}", file=sys.stderr)
            stop_process(backend)
            return 1

        launch_url = pump.launch_url or ""
        origin = origin_of(launch_url)
        print(f"IWS backend ready: {origin}", flush=True)

        if not args.no_health_wait and not wait_for_health(origin, 30.0, backend):
            print(f"The backend did not answer {HEALTH_PATH}; stopping.", file=sys.stderr)
            stop_process(backend)
            return 1

        if args.verify:
            print(f"IWS backend verified: {origin}", flush=True)
            stop_process(backend)
            return 0

        if args.no_ui:
            print("Backend running. Press Ctrl+C to stop.", flush=True)
            try:
                backend.wait()
            except KeyboardInterrupt:
                print("\nStopping IWS backend...", flush=True)
            finally:
                stop_process(backend)
            return 0

        ui_exe = find_ui_executable(root, preset)
        if ui_exe is None:
            print("iws_ui_core executable not found. Build it with --build, or set IWS_UI_EXECUTABLE.",
                  file=sys.stderr)
            stop_process(backend)
            return 1

        compute_exe = find_compute_executable(ui_exe)
        ui_cmd = ui_command(ui_exe, origin, launch_url, args.view, args.arsenal, compute_exe)
        print("Starting IWS UI: " + shlex.join(ui_cmd), flush=True)
        try:
            ui = subprocess.Popen(ui_cmd, cwd=str(root))
        except OSError as error:
            print(f"Cannot start iws_ui_core: {error}", file=sys.stderr)
            stop_process(backend)
            return 1

        exit_code = 0
        try:
            exit_code = ui.wait()
        except KeyboardInterrupt:
            print("\nStopping IWS UI and backend...", flush=True)
            stop_process(ui)
        finally:
            if not args.keep_serving:
                print("Stopping IWS backend...", flush=True)
                stop_process(backend)

        if args.keep_serving and backend.poll() is None:
            print("Backend left running. Press Ctrl+C to stop.", flush=True)
            try:
                backend.wait()
            except KeyboardInterrupt:
                print("\nStopping IWS backend...", flush=True)
                stop_process(backend)
        return exit_code
    except KeyboardInterrupt:
        print("\nStopping IWS...", flush=True)
        stop_process(backend)
        return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="start.py",
        description="One-button start of the Information Welfare System and its native C++ UI.",
    )
    parser.add_argument("--config", default=DEFAULT_CONFIG,
                        help="deployment profile (default: %(default)s)")
    parser.add_argument("--preset", default=None,
                        help="CMake preset used to locate/build the C++ UI "
                             "(default: the platform release preset)")
    parser.add_argument("--build", action="store_true",
                        help="build the Rust system and the C++ UI before starting")
    parser.add_argument("--no-ui", action="store_true",
                        help="start the backend only, without the C++ UI")
    parser.add_argument("--keep-serving", action="store_true",
                        help="keep the backend running after the UI window closes")
    parser.add_argument("--check", action="store_true",
                        help="verify prerequisites (executables, profile) and exit")
    parser.add_argument("--verify", action="store_true",
                        help="start the backend, confirm the launch link and /api/v1/health, "
                             "then stop it (no UI)")
    parser.add_argument("--dry-run", action="store_true",
                        help="print the commands that would run and exit")
    parser.add_argument("--view", default=None,
                        help="initial UI view (chat, projects, sessions, automations, arsenal, "
                             "spear, iws_si)")
    parser.add_argument("--arsenal", default=None,
                        help="open the Arsenal view with this module id")
    parser.add_argument("--startup-timeout", type=float, default=120.0,
                        help="seconds to wait for the launch link (default: %(default)s)")
    parser.add_argument("--no-health-wait", action="store_true",
                        help="skip the /api/v1/health readiness wait")
    return parser


def main(argv: Optional[list[str]] = None) -> int:
    args = build_parser().parse_args(argv)
    root = REPO_ROOT
    preset = args.preset or default_ui_preset()
    config = resolve_config(args.config, root)

    if args.check:
        return run_check(root, preset, config)
    if args.dry_run:
        return run_dry_run(root, preset, config, args)
    return run_start(root, preset, config, args)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        sys.exit(130)
