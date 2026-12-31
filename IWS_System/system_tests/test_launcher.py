"""system_tests/test_launcher.py — the one-button launcher `IWS_System/system_start/start.py`.

Covers the pure helpers (launch-link parsing, command builders, health polling), the `--help`,
`--check` and `--dry-run` modes, and a `--verify` run against an isolated deployment that starts
the real backend, confirms the launch link and `/api/v1/health`, and stops it again.
"""

from __future__ import annotations

import importlib.util
import json
import os
import socket
import subprocess
import sys
import time
import unittest
from pathlib import Path

import system_cli

START_PY = Path(__file__).resolve().parents[1] / "system_start" / "start.py"
SAMPLE_URL = "http://127.0.0.1:8787/#token=5f0c6f1e-2a4c-4c8c-9e3a-1234567890ab"


def load_start_module():
    spec = importlib.util.spec_from_file_location("iws_system_start", START_PY)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def run_launcher(*args, timeout: float = 180.0) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, str(START_PY), *[str(arg) for arg in args]],
        cwd=str(system_cli.REPO_ROOT),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
    )


class LauncherHelperTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.start = load_start_module()

    def test_parse_launch_url_accepts_only_the_interface_line(self):
        self.assertEqual(self.start.parse_launch_url(f"IWS local interface: {SAMPLE_URL}"),
                         SAMPLE_URL)
        self.assertEqual(self.start.parse_launch_url(
            "  IWS local interface: http://127.0.0.1:9000/#token=abc  "),
            "http://127.0.0.1:9000/#token=abc")
        self.assertIsNone(self.start.parse_launch_url("Press Ctrl+C to stop."))
        self.assertIsNone(self.start.parse_launch_url("IWS local interface: not-a-url"))
        self.assertIsNone(self.start.parse_launch_url("IWS local interface: http://x/"))
        self.assertIsNone(self.start.parse_launch_url(""))

    def test_origin_and_token_split(self):
        self.assertEqual(self.start.origin_of(SAMPLE_URL), "http://127.0.0.1:8787")
        self.assertEqual(self.start.token_of(SAMPLE_URL),
                         "5f0c6f1e-2a4c-4c8c-9e3a-1234567890ab")
        self.assertEqual(
            self.start.origin_of("http://127.0.0.1:8787/#token=abc&extra=1"),
            "http://127.0.0.1:8787")
        self.assertEqual(self.start.token_of("http://127.0.0.1:8787/#token=abc&extra=1"), "abc")
        self.assertEqual(self.start.token_of("http://127.0.0.1:8787/"), "")

    def test_command_builders(self):
        backend = self.start.system_command(Path("iws-system.exe"), "profile.toml")
        self.assertEqual(backend, ["iws-system.exe", "--config", "profile.toml", "serve"])
        ui = self.start.ui_command(Path("iws_ui_core.exe"), "http://127.0.0.1:8787", SAMPLE_URL)
        self.assertEqual(
            ui, ["iws_ui_core.exe", "--api", "http://127.0.0.1:8787", "--launch-url", SAMPLE_URL])
        ui = self.start.ui_command(Path("iws_ui_core.exe"), "http://127.0.0.1:8787", SAMPLE_URL,
                                   view="automations", arsenal="zdr_arsenal")
        self.assertEqual(ui[-4:], ["--view", "automations", "--arsenal", "zdr_arsenal"])
        # The compute host next to the UI executable is passed explicitly when present.
        ui = self.start.ui_command(Path("iws_ui_core.exe"), "http://127.0.0.1:8787", SAMPLE_URL,
                                   compute=Path("iws_ui_compute.exe"))
        self.assertEqual(ui[-2:], ["--compute", "iws_ui_compute.exe"])

    def test_wait_for_health_times_out_for_unused_port(self):
        port = system_cli.free_loopback_port()
        self.assertFalse(self.start.wait_for_health(f"http://127.0.0.1:{port}", timeout=0.4))

    def test_default_preset_value(self):
        self.assertIn(self.start.default_ui_preset(), self.start.ui_presets())


class LauncherCliTests(unittest.TestCase):
    def test_help_lists_options(self):
        completed = run_launcher("--help")
        self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
        for flag in ("--config", "--build", "--no-ui", "--keep-serving", "--check", "--verify",
                     "--dry-run", "--view", "--arsenal"):
            self.assertIn(flag, completed.stdout)

    def test_check_reports_missing_profile(self):
        missing = system_cli.REPO_ROOT / "IWS_System" / "runtime" / "profiles" / "missing.toml"
        completed = run_launcher("--check", "--config", missing)
        self.assertNotEqual(completed.returncode, 0, system_cli.combined_output(completed))
        self.assertIn("[check]", completed.stdout)
        self.assertIn("MISSING", completed.stdout)

    def test_check_ok_when_prerequisites_present(self):
        if system_cli.find_system_executable() is None or system_cli.find_ui_executable() is None:
            self.skipTest("iws-system or iws_ui_core executable not built")
        completed = run_launcher("--check")
        self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
        self.assertIn("[check] iws-system version: iws ", completed.stdout)
        self.assertIn("[check] iws_ui_core:", completed.stdout)
        self.assertIn("structurally valid", completed.stdout)
        self.assertIn("[check] OK", completed.stdout)

    def test_dry_run_prints_backend_and_ui_commands(self):
        completed = run_launcher("--dry-run")
        self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
        self.assertIn("backend:", completed.stdout)
        self.assertIn("serve", completed.stdout)
        self.assertIn("--config", completed.stdout)
        self.assertIn("ui:", completed.stdout)
        self.assertIn("--launch-url", completed.stdout)

    def test_dry_run_no_ui_omits_the_ui_command(self):
        completed = run_launcher("--dry-run", "--no-ui")
        self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
        self.assertIn("backend:", completed.stdout)
        self.assertNotIn("ui:", completed.stdout)

    def test_missing_profile_fails_start(self):
        system_cli.require_system_executable()
        missing = system_cli.REPO_ROOT / "IWS_System" / "runtime" / "profiles" / "missing.toml"
        completed = run_launcher("--config", missing, "--verify")
        self.assertEqual(completed.returncode, 1, system_cli.combined_output(completed))
        self.assertIn("Deployment profile not found", completed.stderr)


class LauncherVerifyTests(unittest.TestCase):
    """`--verify` starts the backend from an isolated deployment, checks health and stops it."""

    @classmethod
    def setUpClass(cls):
        system_cli.require_system_executable()
        system_cli.skip_when_serve_tests_disabled()

    def test_verify_starts_backend_checks_health_and_stops(self):
        with system_cli.isolated_deployment() as deployment:
            completed = run_launcher("--config", deployment.config, "--verify")
            self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))

            # The launcher echoed the launch link and the readiness confirmation.
            self.assertIn("IWS local interface: http://127.0.0.1:", completed.stdout)
            self.assertIn("#token=", completed.stdout)
            self.assertIn(f"IWS backend verified: http://127.0.0.1:{deployment.port}",
                          completed.stdout)

            # The service process was stopped again: the isolated port refuses connections.
            deadline = time.monotonic() + 5.0
            while time.monotonic() < deadline:
                with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
                    probe.settimeout(0.5)
                    if probe.connect_ex(("127.0.0.1", deployment.port)) != 0:
                        break
                time.sleep(0.2)
            else:
                self.fail("isolated backend port is still accepting connections after --verify")


class LauncherVerifyFailureTests(unittest.TestCase):
    """`--verify` must fail loudly when the profile cannot be served."""

    @classmethod
    def setUpClass(cls):
        system_cli.require_system_executable()
        system_cli.skip_when_serve_tests_disabled()

    def test_broken_profile_fails_verification(self):
        with system_cli.isolated_deployment() as deployment:
            broken = deployment.config.read_text(encoding="utf-8")
            # Point the IPP declaration at a non-existent file: construction must fail.
            broken = broken.replace('ipp_definition_path = "ipp.agents.json"',
                                    'ipp_definition_path = "missing-declaration.json"')
            deployment.config.write_text(broken, encoding="utf-8")

            completed = run_launcher("--config", deployment.config, "--verify",
                                     "--startup-timeout", "15")
            self.assertNotEqual(completed.returncode, 0, system_cli.combined_output(completed))
            self.assertIn("did not print the launch link", completed.stderr)


if __name__ == "__main__":
    unittest.main()
