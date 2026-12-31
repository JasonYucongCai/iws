"""system_tests/test_system_assets.py — deployment artefacts and runtime snapshots.

Checks the static declarations and the `serve` runtime snapshots that the Auto Work log records:

- four independently bound Agent channels (Claude, Codex, Copilot, Grok) with per-family source
  folders, prompt files and generated manifests (README "Current implementation status");
- the `iws-system` IPP node declaration (`IWS_System/ipp.node.json`, `ipp_version` 0.3.1);
- the system settings (`system.env.json`: limits, guardrails, optional reusable token);
- the snapshots written by a successful `serve`: `IWS_System/runtime/active_profile.json`,
  `IWS_IPP/runtime/active_node.json`, `IWS_Agent/runtime/active_agents.json`,
  `IWS_Agent/IWS_IPP_Agent_core/runtime/control_loop_profiles.json`,
  `IWS_UI/runtime/connection.json`;
- the relocated C++ UI layout (`IWS_UI` root: `ui_core` essential library, `iws_ui` and `arsenal_ui`
  customizations, `ui_tests`, `ui_documents`, `ui_size`, `_source`; archived React client).

Snapshots are generated at run time and absent on a fresh checkout, so those tests skip when the
file does not exist instead of failing.
"""

from __future__ import annotations

import json
import re
import unittest
from pathlib import Path

import system_cli

REPO = system_cli.REPO_ROOT
PROFILES = REPO / "IWS_System" / "runtime" / "profiles"
SUPPLEMENT_PATH = (REPO / "IWS_Kernel" / "IPP_specification" / "IPP_specification_history"
                   / "Agentic_System_Supplement_v0.01.md")


def load_json(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


class DeploymentProfileTests(unittest.TestCase):
    """`deployment.offline.toml`: four offline agent channels on a loopback server."""

    def setUp(self):
        self.profile = PROFILES / "deployment.offline.toml"
        if not self.profile.is_file():
            self.skipTest(f"deployment profile missing: {self.profile}")
        self.text = self.profile.read_text(encoding="utf-8")

    def test_offline_profile_declares_four_agent_channels(self):
        self.assertIn('profile_id = "local-offline"', self.text)
        self.assertIn('entry_channel = "copilot"', self.text)
        self.assertEqual(self.text.count("[[agents]]"), 4)
        for kind in system_cli.AGENT_KINDS:
            self.assertIn(f'kind = "{kind}"', self.text)
        self.assertIn('kind = "deterministic"', self.text)
        self.assertIn("data_directory", self.text)

    def test_server_binds_loopback(self):
        match = re.search(r"\[server\]\s*\n\s*host\s*=\s*\"([^\"]+)\"\s*\n\s*port\s*=\s*(\d+)",
                          self.text)
        self.assertIsNotNone(match, "no [server] host/port pair in the offline profile")
        host, port = match.group(1), int(match.group(2))
        self.assertEqual(host, "127.0.0.1")
        self.assertGreater(port, 0)

    def test_each_agent_entry_keeps_the_binding_fields(self):
        blocks = re.split(r"\[\[agents\]\]", self.text)[1:]
        self.assertEqual(len(blocks), 4)
        for block in blocks:
            for key in ("kind", "mode", "manifest_path", "workspace_root",
                        "allow_write", "allow_shell"):
                self.assertRegex(block, rf"(?m)^{key}\s*=", f"agent block without {key}: {block!r}")


class AgentManifestTests(unittest.TestCase):
    """Generated `agent.<kind>.json` manifests and their prompt files."""

    def test_manifests_exist_and_keep_child_task_budget_zero(self):
        for kind in system_cli.AGENT_KINDS:
            path = PROFILES / f"agent.{kind}.json"
            if not path.is_file():
                self.skipTest(f"agent manifest missing: {path}")
            manifest = load_json(path)
            self.assertEqual(manifest["supplement_id"], "ipp.supplement.agentic")
            self.assertEqual(manifest["owner_channel_id"], kind)
            self.assertEqual(manifest["workflow_id"], f"{kind}-guarded-tool-loop")
            self.assertTrue(manifest["prompt_contract"]["template_ref"])
            self.assertTrue(manifest["tool_contracts"])
            for contract in manifest["tool_contracts"]:
                self.assertIn("tool_id", contract)
                self.assertIn("authority_scope", contract)
            # README: positive execution_budget.max_child_tasks is rejected at construction time.
            self.assertEqual(manifest["execution_budget"].get("max_child_tasks", 0), 0)

    def test_ipp_agents_declaration_lists_the_same_channels(self):
        declaration = PROFILES / "ipp.agents.json"
        if not declaration.is_file():
            self.skipTest(f"IPP declaration missing: {declaration}")
        definition = load_json(declaration)
        self.assertEqual(definition["node_id"], "iws-agents")
        self.assertEqual(len(definition["channels"]), 4)
        self.assertCountEqual(
            [channel["channel_id"] for channel in definition["channels"]],
            system_cli.AGENT_KINDS)
        for channel in definition["channels"]:
            self.assertIn("ipp_object", channel)
            self.assertIn("ipp_executor", channel)

    def test_agent_prompt_and_family_sources_exist(self):
        instructions = REPO / "IWS_Agent" / "IWS_IPP_and_Agent_instructions"
        for kind in system_cli.AGENT_KINDS:
            prompt = instructions / f"{kind}_prompt.md"
            self.assertTrue(prompt.is_file(), prompt)
            self.assertGreater(prompt.stat().st_size, 0)
        for kind in system_cli.AGENT_KINDS:
            self.assertTrue((REPO / "IWS_Agent" / "IWS_IPP_Agent_core" / "src" / kind).is_dir(),
                            f"missing Agent core family folder {kind}")
            self.assertTrue(
                (REPO / "IWS_Agent" / "IWS_IPP_Agent_basic_tools" / "src" / kind).is_dir(),
                f"missing basic tools family folder {kind}")


class IppNodeTests(unittest.TestCase):
    """`IWS_System/ipp.node.json` declares the system status node."""

    def setUp(self):
        self.path = REPO / "IWS_System" / "ipp.node.json"
        if not self.path.is_file():
            self.skipTest(f"node declaration missing: {self.path}")
        self.node = load_json(self.path)

    def test_declaration_identity(self):
        self.assertEqual(self.node["ipp_version"], "0.3.1")
        self.assertEqual(self.node["node_id"], "iws-system")
        self.assertIn("channels", self.node)
        self.assertGreaterEqual(len(self.node["channels"]), 1)

    def test_status_channel_shape(self):
        channels = {channel["channel_id"]: channel for channel in self.node["channels"]}
        self.assertIn("status", channels)
        status = channels["status"]
        ipp_object = status["ipp_object"]
        for part in ("input", "process", "output"):
            self.assertIn(part, ipp_object)
        executor = status["ipp_executor"]
        for part in ("integrity", "policy", "provenance", "error_handling", "edge_capabilities"):
            self.assertIn(part, executor)


class SystemSettingsTests(unittest.TestCase):
    """`system.env.json`: limits, guardrails and the optional reusable sign-in token."""

    def setUp(self):
        self.path = REPO / "IWS_System" / "IWS_System_settings" / "system.env.json"
        if not self.path.is_file():
            self.skipTest(f"system settings missing: {self.path}")
        self.settings = load_json(self.path)

    def test_limits_and_guardrails_ranges(self):
        limits = self.settings["limits"]
        self.assertGreater(limits["max_request_bytes"], 0)
        self.assertGreaterEqual(limits["max_pending_requests"], 1)
        self.assertGreaterEqual(limits["max_concurrent_tasks"], 1)
        self.assertGreater(limits["default_timeout_ms"], 0)
        guardrails = self.settings["guardrails"]
        # README: max_tool_calls 1-128 and max_rounds 1-200 per chat turn.
        self.assertGreaterEqual(guardrails["max_tool_calls"], 1)
        self.assertLessEqual(guardrails["max_tool_calls"], 128)
        self.assertGreaterEqual(guardrails["max_rounds"], 1)
        self.assertLessEqual(guardrails["max_rounds"], 200)

    def test_reusable_token_is_null_or_well_formed(self):
        token = self.settings.get("token")
        if token is not None:
            self.assertIsInstance(token, str)
            # README: 24 to 256 ASCII letters, digits, hyphens, or underscores.
            self.assertRegex(token, r"^[A-Za-z0-9_-]{24,256}$")


class RuntimeSnapshotTests(unittest.TestCase):
    """Snapshots refreshed by a successful `serve` (skipped on a clean checkout)."""

    @staticmethod
    def _snapshot(relative: str) -> dict:
        path = REPO / relative
        if not path.is_file():
            raise unittest.SkipTest(f"runtime snapshot not generated yet: {relative}")
        return load_json(path)

    def test_active_profile_snapshot(self):
        snapshot = self._snapshot("IWS_System/runtime/active_profile.json")
        self.assertEqual(snapshot["module"], "iws-system")
        self.assertIsInstance(snapshot["generated_at_unix_ms"], int)
        payload = snapshot["payload"]
        self.assertRegex(payload["server"]["authority"], r"^127\.0\.0\.1:\d+$")
        self.assertIn("provider", payload)
        self.assertIn("model", payload)
        self.assertIsInstance(payload.get("available_model_profiles"), list)

    def test_active_node_snapshot(self):
        snapshot = self._snapshot("IWS_IPP/runtime/active_node.json")
        payload = snapshot["payload"]
        self.assertEqual(payload["node_id"], "iws-agents")
        self.assertCountEqual(payload["channels"], system_cli.AGENT_KINDS)
        self.assertEqual(payload["entry_channel"], "copilot")
        supplements = payload["construction_evidence"]["supplements"]
        self.assertTrue(supplements)
        for supplement in supplements:
            self.assertEqual(supplement["supplement_id"], "ipp.supplement.agentic")
            self.assertEqual(len(supplement["actual_sha256"]), 64)

    def test_active_agents_snapshot(self):
        snapshot = self._snapshot("IWS_Agent/runtime/active_agents.json")
        agents = snapshot["payload"]["agents"]
        self.assertEqual(len(agents), 4)
        self.assertCountEqual([agent["family"] for agent in agents], system_cli.AGENT_KINDS)
        for agent in agents:
            self.assertEqual(agent["agent_id"], f"iws-{agent['family']}")
            self.assertIn("tool_ids", agent)

    def test_ui_connection_snapshot(self):
        snapshot = self._snapshot("IWS_UI/runtime/connection.json")
        self.assertEqual(snapshot["module"], "iws-ui")
        payload = snapshot["payload"]
        self.assertRegex(payload["api_authority"], r"^127\.0\.0\.1:\d+$")
        self.assertEqual(payload["api_prefix"], "/api/v1")
        self.assertIsInstance(payload["allowed_origins"], list)
        for origin in payload["allowed_origins"]:
            self.assertTrue(origin.startswith("http://127.0.0.1"), origin)


class UiLayoutTests(unittest.TestCase):
    """The native C++ UI: `IWS_UI/ui_core` is the reusable core, `iws_ui`/`arsenal_ui` build on it."""

    def test_native_ui_core_is_present(self):
        root = REPO / "IWS_UI"
        core = root / "ui_core"
        # Top-level build of the UI platform lives in IWS_UI/.
        for name in ("CMakeLists.txt", "CMakePresets.json", "build.ps1", "build.sh", "README.md"):
            self.assertTrue((root / name).is_file(), root / name)
        # Essential, program-independent functionality.
        self.assertTrue((core / "CMakeLists.txt").is_file())
        self.assertTrue((core / "include" / "iws_ui" / "iws_imconfig.h").is_file())
        self.assertTrue((core / "src" / "core").is_dir())
        self.assertTrue((core / "src" / "theme").is_dir())
        self.assertTrue((core / "src" / "widgets").is_dir())
        self.assertTrue((core / "src" / "platform").is_dir())
        self.assertTrue((core / "assets" / "fonts").is_dir())
        # IWS customization and per-arsenal modules built around ui_core.
        self.assertTrue((root / "iws_ui" / "src" / "shell").is_dir())
        self.assertTrue((root / "iws_ui" / "src" / "app" / "main.cpp").is_file())
        self.assertTrue((root / "iws_ui" / "src" / "compute" / "iws_api_worker.cpp").is_file())
        self.assertTrue((root / "arsenal_ui").is_dir())
        # Tests and documents live with the customizations, not inside ui_core.
        self.assertTrue((root / "ui_tests").is_dir())
        self.assertTrue((root / "ui_documents").is_dir())
        self.assertFalse((core / "ui_tests").exists())
        self.assertFalse((core / "ui_documents").exists())
        self.assertFalse((core / "arsenal_ui").exists())
        self.assertFalse((core / "iws_ui").exists())

    def test_process_architecture_modules_are_present(self):
        """ui_size (automatic scaling), ui_management (supervision/IPC), ui_compute (workers)."""
        root = REPO / "IWS_UI"
        core = root / "ui_core"
        self.assertTrue((root / "ui_size" / "include" / "iws_size" / "ui_scale.h").is_file())
        self.assertTrue((root / "ui_size" / "UI_SIZE_SCALING.md").is_file())
        self.assertTrue(
            (core / "ui_management" / "include" / "iws_ui" / "management" / "compute_protocol.h")
            .is_file())
        self.assertTrue(
            (core / "ui_management" / "include" / "iws_ui" / "management" / "compute_pool.h")
            .is_file())
        self.assertTrue(
            (core / "ui_compute" / "include" / "iws_ui" / "compute" / "worker_host.h").is_file())
        self.assertTrue((core / "ui_compute" / "src" / "host_main.cpp").is_file())
        self.assertTrue((root / "cmake" / "IwsCompute.cmake").is_file())

    def test_documents_live_in_ui_documents(self):
        root = REPO / "IWS_UI"
        self.assertTrue((root / "ui_documents" / "IWS_UI_RESTRUCTURE_PLAN.md").is_file())
        self.assertTrue((root / "ui_documents" / "IWS_UI_TECHNICAL_SPECIFICATION.md").is_file())
        self.assertFalse((root / "IWS_UI_RESTRUCTURE_PLAN.md").exists())
        self.assertFalse((root / "IWS_UI_TECHNICAL_SPECIFICATION.md").exists())

    def test_legacy_react_shell_is_archived(self):
        self.assertFalse((REPO / "IWS_UI" / "IWS_UI_system_front").exists())
        self.assertTrue(
            (REPO / "assets" / "20261229 pyside6 IWS_UI" / "IWS_UI_system_front").is_dir())
        self.assertTrue(
            (REPO / "assets" / "20261229 pyside6 IWS_UI" / "RELOCATION.md").is_file())

    def test_ui_core_has_no_generated_layout_residue(self):
        root = REPO / "IWS_UI"
        for folder in (root, root / "ui_core"):
            self.assertFalse((folder / "imgui.ini").exists(),
                             f"imgui.ini must not be written into {folder}")


class ArsenalLayoutTests(unittest.TestCase):
    """Every arsenal follows `IWS_Aresenal/templet_arsenal` and links to `IWS_UI/arsenal_ui`."""

    ARSENALS = REPO / "IWS_Aresenal"
    ARSENAL_UI = REPO / "IWS_UI" / "arsenal_ui"
    NOT_ARSENALS = {"templet_arsenal", "_python_env", "IWS_Arsenal_IPP_coordination"}
    TEMPLATE_DIRS = (
        "_data", "_data/assets", "_methodologies", "_representations", "_representations/ui",
        "_representations/ui_core", "_shared_system_and_IPP", "_si", "_source", "_spear",
        "_subsystem", "_subsystem/system_core", "_subsystem/system_start",
        "_subsystem/system_test", "_tools",
    )

    def _arsenals(self):
        if not self.ARSENALS.is_dir():
            self.skipTest("IWS_Aresenal is not present in this checkout")
        names = sorted(p.name for p in self.ARSENALS.iterdir()
                       if p.is_dir() and p.name not in self.NOT_ARSENALS)
        if not names:
            self.skipTest("no arsenal folders in this checkout")
        return names

    def test_todo_list_lives_in_iws_aresenal(self):
        todo = self.ARSENALS / "Arsenal_restructure_todo.md"
        if not self.ARSENALS.is_dir():
            self.skipTest("IWS_Aresenal is not present in this checkout")
        self.assertTrue(todo.is_file(), todo)
        self.assertIn("- [ ]", todo.read_text(encoding="utf-8"))

    def test_every_arsenal_has_the_template_skeleton(self):
        for name in self._arsenals():
            base = self.ARSENALS / name
            for rel in self.TEMPLATE_DIRS:
                self.assertTrue((base / rel).is_dir(), f"{name}: missing {rel}")

    def test_every_arsenal_has_requirements_and_ui_restructure_note(self):
        for name in self._arsenals():
            base = self.ARSENALS / name
            self.assertTrue((base / "requirements.txt").is_file(), f"{name}: requirements.txt")
            note = base / "ui_restructure.md"
            self.assertTrue(note.is_file(), f"{name}: ui_restructure.md")
            self.assertIn("arsenal_ui/", note.read_text(encoding="utf-8"))

    def test_every_arsenal_has_an_arsenal_ui_module_slot(self):
        for name in self._arsenals():
            module = self.ARSENAL_UI / name
            self.assertTrue((module / "CMakeLists.txt").is_file(), f"{name}: CMakeLists.txt")
            self.assertTrue((module / "src" / "module.cpp").is_file(), f"{name}: module.cpp")
            self.assertTrue((module / "README.md").is_file(), f"{name}: README.md")
        cmake = (self.ARSENAL_UI / "CMakeLists.txt").read_text(encoding="utf-8")
        for name in self._arsenals():
            self.assertIn(f"add_subdirectory({name})", cmake, f"{name} is not registered in CMake")


if __name__ == "__main__":
    unittest.main()
