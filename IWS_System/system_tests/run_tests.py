#!/usr/bin/env python3
"""system_tests/run_tests.py — runs the IWS system-level test suite.

Usage:
    python IWS_System\\system_tests\\run_tests.py            # all tests (verbose)
    python IWS_System\\system_tests\\run_tests.py system_cli # filter modules by name substring

Environment:
    IWS_SYSTEM_EXECUTABLE          override the Rust iws-system executable
    IWS_UI_EXECUTABLE              override the native C++ iws_ui executable
    IWS_SYSTEM_SKIP_SERVE_TESTS=1  skip tests that launch `iws-system serve`
    IWS_UI_HEADLESS_CI=1           skip tests that need an OpenGL context

Python 3.9+ standard library only.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent


def main(argv: list[str]) -> int:
    if str(HERE) not in sys.path:
        sys.path.insert(0, str(HERE))
    pattern = f"test_*{argv[0]}*.py" if argv else "test_*.py"
    suite = unittest.defaultTestLoader.discover(str(HERE), pattern=pattern, top_level_dir=str(HERE))
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    return 0 if result.wasSuccessful() else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
