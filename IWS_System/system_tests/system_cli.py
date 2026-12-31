"""system_tests/system_cli.py — shared harness for the IWS system-level tests.

The tests in this folder drive the real executables of the repository or inspect the deployment
artefacts that the Auto Work log records:

- `find_system_executable` / `run_system`: the Rust `iws-system` CLI (`validate`, `doctor`, `init`,
  `serve`). Override the executable with `IWS_SYSTEM_EXECUTABLE`; otherwise `target/release` and
  `target/debug` are searched.
- `find_ui_executable`: the native C++ UI process executable `iws_ui_core` built by
  `IWS_UI` (override with `IWS_UI_EXECUTABLE`); `find_compute_executable` locates the
  `iws_ui_compute` host next to it (override with `IWS_UI_COMPUTE`).
- `isolated_deployment`: copies the offline profile, the IPP Agentic supplement and the agent
  instruction files into a throw-away directory and rewrites the server port and the agent
  workspace roots, so `serve` never opens the real workspace databases or writes runtime snapshots.
- `start_service`: starts `iws-system serve` on such an isolated deployment, waits for the
  `IWS local interface:` launch link and returns a `Service` object with the origin and token.

Python 3.9+ standard library only (matches IWS_Kernel/SI_protocol/si_tests).
"""

from __future__ import annotations

import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any, Optional

REPO_ROOT = Path(__file__).resolve().parents[2]
SYSTEM_PROFILE = REPO_ROOT / "IWS_System" / "runtime" / "profiles" / "deployment.offline.toml"
LAUNCH_PREFIX = "IWS local interface: "
HEALTH_PATH = "/api/v1/health"
AGENT_KINDS = ("claude", "codex", "copilot", "grok")


# ---------------------------------------------------------------------------
# Executables
# ---------------------------------------------------------------------------
def exe_suffix() -> str:
    return ".exe" if os.name == "nt" else ""


def find_system_executable() -> Optional[Path]:
    """Locates the Rust `iws-system` CLI executable."""
    override = os.environ.get("IWS_SYSTEM_EXECUTABLE")
    if override:
        candidate = Path(override).expanduser()
        if candidate.is_file():
            return candidate
    for build in ("release", "debug"):
        candidate = REPO_ROOT / "target" / build / ("iws-system" + exe_suffix())
        if candidate.is_file():
            return candidate
    return None


def find_ui_executable() -> Optional[Path]:
    """Locates the native C++ UI process executable `iws_ui_core` built by IWS_UI."""
    override = os.environ.get("IWS_UI_EXECUTABLE")
    if override:
        candidate = Path(override).expanduser()
        if candidate.is_file():
            return candidate
    if os.name == "nt":
        presets = ["win-msvc-release", "win-msvc-debug"]
    elif sys.platform == "darwin":
        presets = ["macos-clang-release", "macos-clang-debug"]
    else:
        presets = ["linux-gcc-release", "linux-gcc-debug", "linux-clang-debug"]
    for preset in presets:
        candidate = (REPO_ROOT / "IWS_UI" / "build" / preset / "bin"
                     / ("iws_ui_core" + exe_suffix()))
        if candidate.is_file():
            return candidate
    return None


def find_compute_executable(ui_executable: Optional[Path] = None) -> Optional[Path]:
    """Locates the compute host `iws_ui_compute` (next to the UI executable by default)."""
    override = os.environ.get("IWS_UI_COMPUTE")
    if override:
        candidate = Path(override).expanduser()
        if candidate.is_file():
            return candidate
    ui = ui_executable or find_ui_executable()
    if ui is None:
        return None
    candidate = ui.parent / ("iws_ui_compute" + exe_suffix())
    return candidate if candidate.is_file() else None


def require_system_executable() -> Path:
    """Returns the iws-system executable or skips the test with a clear reason."""
    executable = find_system_executable()
    if executable is None:
        raise unittest.SkipTest(
            "iws-system executable not built (run `cargo build -p iws-system` or set "
            "IWS_SYSTEM_EXECUTABLE)")
    return executable


def require_ui_executable() -> Path:
    """Returns the iws_ui_core executable or skips the test with a clear reason."""
    executable = find_ui_executable()
    if executable is None:
        raise unittest.SkipTest(
            "iws_ui_core executable not built (run IWS_UI/build.ps1 or set "
            "IWS_UI_EXECUTABLE)")
    return executable


def skip_when_serve_tests_disabled() -> None:
    """Skips tests that launch `iws-system serve` when IWS_SYSTEM_SKIP_SERVE_TESTS is set."""
    value = os.environ.get("IWS_SYSTEM_SKIP_SERVE_TESTS", "").strip().lower()
    if value not in ("", "0", "false", "no"):
        raise unittest.SkipTest("serve tests disabled by IWS_SYSTEM_SKIP_SERVE_TESTS")


def skip_when_headless_ci() -> None:
    """Skips tests that need an OpenGL context when IWS_UI_HEADLESS_CI is set."""
    value = os.environ.get("IWS_UI_HEADLESS_CI", "").strip().lower()
    if value not in ("", "0", "false", "no"):
        raise unittest.SkipTest("GL UI tests skipped by IWS_UI_HEADLESS_CI")


# ---------------------------------------------------------------------------
# CLI helpers
# ---------------------------------------------------------------------------
def run_system(args, *, config=None, timeout: float = 120.0,
               cwd: Optional[Path] = None) -> subprocess.CompletedProcess:
    """Runs `iws-system [--config <profile>] <args...>` and captures text output."""
    executable = require_system_executable()
    command = [str(executable)]
    if config is not None:
        command += ["--config", str(config)]
    command += [str(part) for part in args]
    return subprocess.run(
        command,
        cwd=str(cwd or REPO_ROOT),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
    )


def run_ui(args, *, timeout: float = 120.0) -> subprocess.CompletedProcess:
    """Runs `iws_ui_core <args...>` and captures text output."""
    executable = require_ui_executable()
    return subprocess.run(
        [str(executable)] + [str(part) for part in args],
        cwd=str(REPO_ROOT),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
    )


def combined_output(completed: subprocess.CompletedProcess) -> str:
    """stdout + stderr for assertion messages."""
    return f"stdout: {completed.stdout!r}\nstderr: {completed.stderr!r}"


def require_compute_executable() -> Path:
    """Returns the iws_ui_compute host executable or skips the test with a clear reason."""
    executable = find_compute_executable()
    if executable is None:
        raise unittest.SkipTest(
            "iws_ui_compute host not built next to iws_ui_core (set IWS_UI_COMPUTE)")
    return executable


def run_compute(args, *, timeout: float = 60.0) -> subprocess.CompletedProcess:
    """Runs `iws_ui_compute <args...>` and captures text output."""
    executable = require_compute_executable()
    return subprocess.run(
        [str(executable)] + [str(part) for part in args],
        cwd=str(REPO_ROOT),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
    )


# ---------------------------------------------------------------------------
# Launch link and HTTP helpers
# ---------------------------------------------------------------------------
def parse_launch_url(line: str) -> Optional[str]:
    """Extracts the launch link from a `serve` output line."""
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


def header_value(headers: Any, name: str) -> Optional[str]:
    """Case-insensitive header lookup for HTTPMessage or a plain dict."""
    if headers is None:
        return None
    getter = getattr(headers, "get", None)
    if getter is not None and not isinstance(headers, dict):
        value = getter(name)
        if value is not None:
            return value
    for key, value in dict(headers).items():
        if str(key).lower() == name.lower():
            return value
    return None


def http_get(url: str, cookie: Optional[str] = None, timeout: float = 5.0):
    """GET a URL; returns (status, body text, headers) including 4xx/5xx responses."""
    request = urllib.request.Request(url, method="GET")
    if cookie:
        request.add_header("Cookie", cookie)
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return response.status, response.read().decode("utf-8", "replace"), response.headers
    except urllib.error.HTTPError as error:
        return error.code, error.read().decode("utf-8", "replace"), error.headers


def http_post_json(url: str, payload: dict, timeout: float = 5.0):
    """POST JSON; returns (status, body text, headers) including 4xx/5xx responses."""
    body = json.dumps(payload).encode("utf-8")
    request = urllib.request.Request(
        url,
        data=body,
        method="POST",
        headers={"Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return response.status, response.read().decode("utf-8", "replace"), response.headers
    except urllib.error.HTTPError as error:
        return error.code, error.read().decode("utf-8", "replace"), error.headers


def free_loopback_port() -> int:
    """Returns one currently free TCP port on 127.0.0.1."""
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        probe.bind(("127.0.0.1", 0))
        return int(probe.getsockname()[1])


# ---------------------------------------------------------------------------
# Isolated deployment (never touches the real workspace data)
# ---------------------------------------------------------------------------
class IsolatedDeployment:
    """A throw-away copy of the offline deployment for `serve`/`validate` tests."""

    def __init__(self, root: Path, config: Path, workspace: Path, port: int):
        self.root = root
        self.config = config
        self.workspace = workspace
        self.port = port

    def __enter__(self) -> "IsolatedDeployment":
        return self

    def __exit__(self, *exc_info) -> None:
        self.cleanup()

    def cleanup(self) -> None:
        shutil.rmtree(self.root, ignore_errors=True)


def isolated_deployment() -> IsolatedDeployment:
    """Copies the profile, supplement and agent prompts into a temporary directory.

    Layout (mirrors the real workspace so the `../../..` supplement path resolves):
        <root>/app/IWS_System/runtime/profiles/deployment.offline.toml
        <root>/app/IWS_Kernel/IPP_specification/IPP_specification_history/Agentic_System_Supplement_v0.01.md
        <root>/app/workspace/IWS_Agent/IWS_IPP_and_Agent_instructions/*
    The server port is replaced with a free loopback port and each agent `workspace_root` points at
    the temporary workspace, so `serve` never reads or writes the real workspace databases.
    """
    root = Path(tempfile.mkdtemp(prefix="iws_system_test_"))
    app = root / "app"
    profiles = app / "IWS_System" / "runtime" / "profiles"
    profiles.mkdir(parents=True)

    source_profiles = REPO_ROOT / "IWS_System" / "runtime" / "profiles"
    for item in source_profiles.iterdir():
        if item.name == ".env.browser-check.toml":
            continue
        if item.is_dir():
            shutil.copytree(item, profiles / item.name)
        else:
            shutil.copy2(item, profiles / item.name)

    supplement_dir = app / "IWS_Kernel" / "IPP_specification" / "IPP_specification_history"
    supplement_dir.mkdir(parents=True)
    shutil.copy2(
        REPO_ROOT / "IWS_Kernel" / "IPP_specification" / "IPP_specification_history"
        / "Agentic_System_Supplement_v0.01.md",
        supplement_dir,
    )

    workspace = app / "workspace"
    (workspace / "IWS_Agent").mkdir(parents=True)
    shutil.copytree(
        REPO_ROOT / "IWS_Agent" / "IWS_IPP_and_Agent_instructions",
        workspace / "IWS_Agent" / "IWS_IPP_and_Agent_instructions",
    )

    port = free_loopback_port()
    config = profiles / "deployment.offline.toml"
    text = config.read_text(encoding="utf-8")
    text, port_count = re.subn(r"(?m)^port = \d+", f"port = {port}", text)
    text, root_count = re.subn(r'(?m)^workspace_root = ".*"$',
                               f'workspace_root = "{workspace.as_posix()}"', text)
    if port_count == 0 or root_count == 0:
        raise AssertionError("isolated_deployment: unexpected deployment.offline.toml shape "
                             f"(ports replaced: {port_count}, workspace roots replaced: {root_count})")
    config.write_text(text, encoding="utf-8")
    return IsolatedDeployment(root, config, workspace, port)


# ---------------------------------------------------------------------------
# Service session
# ---------------------------------------------------------------------------
def stop_process(process: Optional[subprocess.Popen], timeout: float = 5.0) -> None:
    """Terminates a child process, escalating to kill when it does not stop."""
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


class Service:
    """A running isolated `iws-system serve` process."""

    def __init__(self, process: subprocess.Popen, reader: threading.Thread,
                 launch_url: str, lines: list):
        self.process = process
        self._reader = reader
        self._lines = lines
        self.launch_url = launch_url
        self.origin = origin_of(launch_url)
        self.token = token_of(launch_url)

    def output(self) -> str:
        return "\n".join(self._lines)

    def stop(self) -> None:
        stop_process(self.process)
        self._reader.join(timeout=5)

    def __enter__(self) -> "Service":
        return self

    def __exit__(self, *exc_info) -> None:
        self.stop()


def start_service(config: Path, timeout: float = 120.0) -> Service:
    """Starts `iws-system --config <config> serve` and waits for its launch link."""
    executable = require_system_executable()
    process = subprocess.Popen(
        [str(executable), "--config", str(config), "serve"],
        cwd=str(REPO_ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        bufsize=1,
    )

    lines: list[str] = []
    launch: dict = {}
    ready = threading.Event()

    def pump() -> None:
        try:
            for raw in iter(process.stdout.readline, ""):
                line = raw.rstrip("\r\n")
                lines.append(line)
                if "launch_url" not in launch:
                    url = parse_launch_url(line)
                    if url is not None:
                        launch["launch_url"] = url
                        ready.set()
        finally:
            ready.set()

    reader = threading.Thread(target=pump, daemon=True)
    reader.start()
    ready.wait(timeout)
    if "launch_url" not in launch:
        stop_process(process)
        reader.join(timeout=5)
        raise AssertionError(
            "iws-system serve did not print the launch link within "
            f"{timeout:.0f} s; output:\n" + "\n".join(lines[-12:]))
    return Service(process, reader, launch["launch_url"], lines)


def wait_for_service_ready(service: Service, timeout: float = 30.0) -> bool:
    """Polls the isolated service health endpoint until `status: ready`."""
    deadline = time.monotonic() + timeout
    url = service.origin + HEALTH_PATH
    while time.monotonic() < deadline:
        if service.process.poll() is not None:
            return False
        try:
            status, body, _ = http_get(url, timeout=2.0)
            if status == 200 and json.loads(body).get("status") == "ready":
                return True
        except (ValueError, OSError):
            pass
        time.sleep(0.15)
    return False
