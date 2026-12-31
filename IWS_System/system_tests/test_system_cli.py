"""system_tests/test_system_cli.py — CLI contracts of the Rust `iws-system` executable.

Based on the Auto Work log and the runbook statements about System construction and operations:

- `validate` and `doctor` perform read-only inspection of a deployment profile and must not activate
  runtime services ("runtime and storage were not activated", README "Checks", IWS-022).
- `init` generates the four Rust agent manifests, their IPP declaration, the offline deployment
  profile and the prompt/schema/evaluation resources, and refuses to overwrite existing files.
- A generated profile is accepted by `validate` once its supplement file exists.
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

import system_cli


class ValidateCommandTests(unittest.TestCase):
    """`validate` / `doctor` inspect the offline deployment read-only."""

    @classmethod
    def setUpClass(cls):
        system_cli.require_system_executable()

    def test_offline_profile_is_structurally_valid(self):
        completed = system_cli.run_system(["validate"], config=system_cli.SYSTEM_PROFILE)
        self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
        self.assertIn('Profile "local-offline" is structurally valid', completed.stdout)
        self.assertIn('IPP node "iws-agents"', completed.stdout)
        self.assertIn("4 channels", completed.stdout)
        self.assertIn("runtime and storage were not activated", completed.stdout)

    def test_doctor_matches_validate(self):
        completed = system_cli.run_system(["doctor"], config=system_cli.SYSTEM_PROFILE)
        self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
        self.assertIn("structurally valid", completed.stdout)
        self.assertIn("runtime and storage were not activated", completed.stdout)

    def test_missing_profile_fails(self):
        missing = (system_cli.REPO_ROOT / "IWS_System" / "runtime" / "profiles"
                   / "does-not-exist-profile.toml")
        completed = system_cli.run_system(["validate"], config=missing)
        self.assertNotEqual(completed.returncode, 0, system_cli.combined_output(completed))
        self.assertIn("cannot resolve settings path", completed.stdout + completed.stderr)

    def test_malformed_profile_fails(self):
        with tempfile.TemporaryDirectory(prefix="iws_bad_profile_") as tmp:
            bad = Path(tmp) / "bad.toml"
            bad.write_text("not = [valid\n", encoding="utf-8")
            completed = system_cli.run_system(["validate"], config=bad)
            self.assertNotEqual(completed.returncode, 0, system_cli.combined_output(completed))
            self.assertIn("deployment TOML is invalid", completed.stdout + completed.stderr)

    def test_version_reports_cli_name(self):
        completed = system_cli.run_system(["--version"])
        self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
        self.assertTrue(completed.stdout.strip().startswith("iws "), completed.stdout)


class InitCommandTests(unittest.TestCase):
    """`init` generates the four-agent runtime profiles in a new workspace."""

    @classmethod
    def setUpClass(cls):
        system_cli.require_system_executable()

    @staticmethod
    def _init(root: Path, profiles: Path, workspace: Path):
        return system_cli.run_system(
            ["init", "--directory", str(profiles), "--workspace", str(workspace)])

    def test_init_creates_four_agent_profiles_in_temp_workspace(self):
        with tempfile.TemporaryDirectory(prefix="iws_init_") as tmp:
            root = Path(tmp)
            profiles = root / "profiles"
            workspace = root / "workspace"
            workspace.mkdir()

            completed = self._init(root, profiles, workspace)
            self.assertEqual(completed.returncode, 0, system_cli.combined_output(completed))
            self.assertIn("Created four Rust agent manifests", completed.stdout)

            for kind in system_cli.AGENT_KINDS:
                manifest_path = profiles / f"agent.{kind}.json"
                self.assertTrue(manifest_path.is_file(), manifest_path)
                manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
                self.assertEqual(manifest["supplement_id"], "ipp.supplement.agentic")
                self.assertEqual(manifest["owner_channel_id"], kind)
                self.assertEqual(manifest["agent_id"], f"iws-{kind}")
                self.assertEqual(manifest["workflow_id"], f"{kind}-guarded-tool-loop")
                self.assertTrue(manifest.get("tool_contracts"),
                                f"agent.{kind}.json has no tool contracts")
                budget = manifest.get("execution_budget", {})
                # The runtime rejects positive child-task budgets; manifests must keep 0 (README).
                self.assertEqual(budget.get("max_child_tasks", 0), 0)

            definition = json.loads((profiles / "ipp.agents.json").read_text(encoding="utf-8"))
            self.assertEqual(definition["node_id"], "iws-agents")
            self.assertEqual(
                sorted(channel["channel_id"] for channel in definition["channels"]),
                sorted(system_cli.AGENT_KINDS))

            profile_text = (profiles / "deployment.offline.toml").read_text(encoding="utf-8")
            self.assertIn('profile_id = "local-offline"', profile_text)
            self.assertEqual(profile_text.count("[[agents]]"), 4)
            self.assertIn('kind = "deterministic"', profile_text)

            for relative in (
                "resources/prompts/offline-assistant.md",
                "resources/schemas/chat-response-v1.json",
                "resources/schemas/chat-response-v2.json",
                "resources/evaluation/offline-fixture.md",
            ):
                self.assertTrue((profiles / relative).is_file(), relative)

            for relative in (
                "IWS_Agent/runtime",
                "IWS_Agent/IWS_IPP_Agent_core/runtime",
                "IWS_Agent/IWS_IPP_Agent_basic_tools/runtime",
                "IWS_Aresenal/IWS_Agent_Advanced_Tools/runtime",
                "IWS_IPP/runtime",
                "IWS_System/runtime",
                "IWS_UI/runtime",
            ):
                self.assertTrue((workspace / relative).is_dir(), relative)

    def test_init_refuses_to_overwrite_existing_profiles(self):
        with tempfile.TemporaryDirectory(prefix="iws_init_twice_") as tmp:
            root = Path(tmp)
            profiles = root / "profiles"
            workspace = root / "workspace"
            workspace.mkdir()

            first = self._init(root, profiles, workspace)
            self.assertEqual(first.returncode, 0, system_cli.combined_output(first))
            before = (profiles / "agent.copilot.json").read_bytes()

            second = self._init(root, profiles, workspace)
            self.assertNotEqual(second.returncode, 0, system_cli.combined_output(second))
            output = (second.stdout + second.stderr).lower()
            self.assertIn("cannot read settings", output)
            self.assertIn("exists", output)
            self.assertEqual((profiles / "agent.copilot.json").read_bytes(), before)

    def test_init_then_validate_generated_profile(self):
        with tempfile.TemporaryDirectory(prefix="iws_init_validate_") as tmp:
            root = Path(tmp)
            app = root / "app"
            profiles = app / "profiles"
            workspace = app / "workspace"
            workspace.mkdir(parents=True)

            created = self._init(root, profiles, workspace)
            self.assertEqual(created.returncode, 0, system_cli.combined_output(created))

            # The generated declaration points at the workspace-relative supplement file.
            supplement_dir = (workspace / "IWS_Kernel" / "IPP_specification"
                              / "IPP_specification_history")
            supplement_dir.mkdir(parents=True)
            source = (system_cli.REPO_ROOT / "IWS_Kernel" / "IPP_specification"
                      / "IPP_specification_history" / "Agentic_System_Supplement_v0.01.md")
            (supplement_dir / source.name).write_bytes(source.read_bytes())

            validated = system_cli.run_system(
                ["validate"], config=profiles / "deployment.offline.toml")
            self.assertEqual(validated.returncode, 0, system_cli.combined_output(validated))
            self.assertIn('Profile "local-offline" is structurally valid', validated.stdout)
            self.assertIn('IPP node "iws-agents"', validated.stdout)


if __name__ == "__main__":
    unittest.main()
