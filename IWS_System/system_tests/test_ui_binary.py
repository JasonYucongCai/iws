"""system_tests/test_ui_binary.py — the native C++ UI process executable (`iws_ui_core`).

The C++ unit and headless widget tests live in `IWS_UI/ui_core/ui_tests`; this module checks the
system-level integration of the built binaries: CLI surface, the GL smoke test, PNG screenshot
capture and the compute host (`iws_ui_compute`) described in
IWS_UI_TECHNICAL_SPECIFICATION.md §7.7/§12.4/§13 and UI_PROCESS_ARCHITECTURE.md.

The GL tests skip when `iws_ui_core` was not built or `IWS_UI_HEADLESS_CI` is set.
"""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import system_cli

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


class UiCliTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        system_cli.require_ui_executable()

    def test_help_lists_the_documented_options(self):
        completed = system_cli.run_ui(["--help"])
        self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
        for flag in ("--api", "--connection", "--launch-url", "--token-stdin", "--view",
                     "--arsenal", "--width", "--height", "--scale", "--no-compute",
                     "--compute", "--compute-workers", "--smoke-test", "--screenshot",
                     "--frames", "--reset-layout", "--reduce-motion", "--demo", "--log-level",
                     "--log-file"):
            self.assertIn(flag, completed.stdout, f"{flag} missing from --help")

    def test_compute_host_lists_its_workers(self):
        compute = system_cli.find_compute_executable()
        if compute is None:
            self.skipTest("iws_ui_compute was not built next to iws_ui_core")
        completed = system_cli.run_compute(["--list"])
        self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
        self.assertIn("iws_api", completed.stdout)
        self.assertIn("markdown", completed.stdout)


class UiGlTests(unittest.TestCase):
    """Tests that need an OpenGL context (skipped on headless CI)."""

    @classmethod
    def setUpClass(cls):
        system_cli.require_ui_executable()
        system_cli.skip_when_headless_ci()

    def test_smoke_test_exits_zero(self):
        with tempfile.TemporaryDirectory(prefix="iws_ui_smoke_") as tmp:
            completed = system_cli.run_ui(
                ["--smoke-test", "--frames", "3", "--log-level", "error",
                 "--log-file", str(Path(tmp) / "iws_ui.log")])
            self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))

    def test_screenshot_writes_a_png(self):
        with tempfile.TemporaryDirectory(prefix="iws_ui_shot_") as tmp:
            screenshot = Path(tmp) / "shot.png"
            completed = system_cli.run_ui(
                ["--screenshot", str(screenshot), "--frames", "10", "--log-level", "error",
                 "--log-file", str(Path(tmp) / "iws_ui.log")])
            self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
            self.assertTrue(screenshot.is_file(), "iws_ui_core --screenshot did not write a file")
            data = screenshot.read_bytes()
            self.assertTrue(data.startswith(PNG_SIGNATURE), "screenshot is not a PNG")
            self.assertGreater(len(data), 1024)

    def test_scale_flag_changes_rendering(self):
        """--scale pins the layout scale (IWS_UI/ui_size/UI_SIZE_SCALING.md)."""
        with tempfile.TemporaryDirectory(prefix="iws_ui_scale_") as tmp:
            small = Path(tmp) / "scale_1.png"
            large = Path(tmp) / "scale_15.png"
            log = str(Path(tmp) / "iws_ui.log")
            base = ["--width", "1200", "--height", "800", "--frames", "8",
                    "--log-level", "error", "--log-file", log]
            first = system_cli.run_ui(base + ["--scale", "1", "--screenshot", str(small)])
            self.assertEqual(first.returncode, 0, system_cli.combined_output(first))
            second = system_cli.run_ui(base + ["--scale", "1.5", "--screenshot", str(large)])
            self.assertEqual(second.returncode, 0, system_cli.combined_output(second))
            self.assertTrue(small.is_file() and large.is_file())
            self.assertNotEqual(small.read_bytes(), large.read_bytes(),
                                "--scale did not change the rendered frame")

    def test_screenshot_of_a_named_view(self):
        with tempfile.TemporaryDirectory(prefix="iws_ui_view_") as tmp:
            screenshot = Path(tmp) / "automations.png"
            completed = system_cli.run_ui(
                ["--view", "automations", "--screenshot", str(screenshot), "--frames", "10",
                 "--log-level", "error", "--log-file", str(Path(tmp) / "iws_ui.log")])
            self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
            self.assertTrue(screenshot.is_file())
            self.assertGreater(screenshot.stat().st_size, 1024)


if __name__ == "__main__":
    unittest.main()
