"""Exercise component boundaries, real Git ranges, and the required CI gate."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from ci_impact import CHECKS, COMPONENTS, classify, changed_paths, delivery_is_current, event_plan, gate_errors


class ImpactTests(unittest.TestCase):
    def selected(self, *paths):
        return {name for name, enabled in classify(paths).items() if enabled}

    def test_personal_client_and_protocol_boundaries(self):
        for path in ("crates/cli/src/main.rs", "apps/desktop/src/main.tsx",
                     "apps/desktop/src-tauri/Cargo.toml", "crates/bridge/src/api.rs",
                     "packages/clumsies/skills/personal-memory/SKILL.md"):
            self.assertEqual(self.selected(path), {"desktop"})
        self.assertEqual(self.selected("crates/clumsiesd/src/personal/mod.rs"), {"desktop", "server"})

    def test_shared_types_and_cloud_are_validated_together(self):
        for path in ("crates/memory/src/record.rs", "Cargo.lock", "crates/server/src/lib.rs"):
            self.assertEqual(self.selected(path), {"server", "desktop", "server_image", "server_delivery"})

    def test_public_and_design_documents_have_different_destinations(self):
        for path in ("human/model.md", "README.md", "crates/server/README.md"):
            self.assertEqual(self.selected(path), {"docs"})
        self.assertEqual(self.selected("site/index.html"), {"docs", "site_delivery"})
        self.assertEqual(self.selected("deploy/downloads/0.21.0.sha256"), {"docs", "scripts", "site_delivery"})
        self.assertEqual(self.selected("docs/guide.md"), {"docs", "site_delivery"})
        self.assertEqual(self.selected("deploy/observability/test.py"), {"scripts"})
        self.assertEqual(self.selected("deploy/observability/prometheus/rules.yml"), {"scripts", "observability_delivery"})

    def test_unknown_paths_and_ci_control_plane_fail_closed(self):
        for path in ("new-component/source.ext", ".gitignore", ".github/workflows/ci.yml", "dev/ci_impact.py", "dev/test_ci_impact.py"):
            self.assertEqual(self.selected(path), set(COMPONENTS))
        self.assertEqual(self.selected(), set())
        self.assertEqual(self.selected("README.md", "crates/server/src/main.rs"), {"docs", "server", "desktop", "server_image", "server_delivery"})

    def test_manual_and_missing_ranges_run_full_validation(self):
        for event_name, event in (
            ("workflow_dispatch", {}), ("push", {"before": "0" * 40, "after": "a" * 40}),
            ("push", {}), ("pull_request", {}), ("unknown", {}),
        ):
            plan, reason = event_plan(event_name, event)
            self.assertTrue(all(plan.values()), reason)

    def test_gate_distinguishes_planned_skips_from_failure_or_missing_results(self):
        plan = classify(["README.md"])
        needs = {name: {"result": "success" if plan[name] else "skipped"} for name in CHECKS}
        needs["checks"] = {"result": "success"}
        needs["changes"] = {"result": "success", "outputs": {"plan": json.dumps(plan)}}
        self.assertEqual(gate_errors(needs), [])
        for name in ("changes", "checks", *CHECKS):
            for result in ("failure", "cancelled", "timed_out", None):
                with self.subTest(name=name, result=result):
                    changed = json.loads(json.dumps(needs))
                    changed[name]["result"] = result
                    self.assertTrue(gate_errors(changed))
        for name in ("changes", "checks", "docs"):
            changed = json.loads(json.dumps(needs))
            changed[name]["result"] = "skipped"
            self.assertTrue(gate_errors(changed))
        for invalid in ("{}", "null", "not-json", json.dumps({name: "false" for name in COMPONENTS})):
            needs["changes"]["outputs"]["plan"] = invalid
            self.assertTrue(gate_errors(needs))



class GitRangeTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory(prefix="clumsies-ci-test-")
        self.previous = Path.cwd()
        os.chdir(self.directory.name)
        self.addCleanup(self.directory.cleanup)
        self.addCleanup(os.chdir, self.previous)
        self.run_git("init", "-q", "-b", "main")
        self.run_git("config", "user.name", "CI Test")
        self.run_git("config", "user.email", "ci-test@example.invalid")
        self.base = self.commit("README.md", "base")

    def run_git(self, *args):
        return subprocess.check_output(["git", *args], stderr=subprocess.PIPE).decode().strip()

    def commit(self, path, content):
        file = Path(path)
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(content)
        self.run_git("add", "-A")
        self.run_git("commit", "-qm", "test change")
        return self.run_git("rev-parse", "HEAD")

    def test_push_range_keeps_earlier_code_when_last_commit_is_docs(self):
        self.commit("crates/server/src/main.rs", "server")
        head = self.commit("README.md", "documentation")
        plan, _ = event_plan("push", {"before": self.base, "after": head})
        self.assertTrue(plan["server"])
        self.assertTrue(plan["server_delivery"])
        self.assertTrue(plan["docs"])

    def test_pull_request_uses_merge_base_without_including_unrelated_main_changes(self):
        self.run_git("checkout", "-qb", "topic")
        head = self.commit("README.md", "topic docs")
        self.run_git("checkout", "-q", "main")
        base = self.commit("crates/server/src/main.rs", "unrelated main change")
        plan, _ = event_plan("pull_request", {"pull_request": {"base": {"sha": base}, "head": {"sha": head}}})
        self.assertEqual({key for key, value in plan.items() if value}, {"docs"})

    def test_renames_deletions_and_unusual_filenames_do_not_hide_source_changes(self):
        base = self.commit("crates/server/src/old.rs", "source")
        Path("docs").mkdir()
        self.run_git("mv", "crates/server/src/old.rs", "docs/renamed.md")
        head = self.commit("docs/spaces and\nnewlines.md", "docs")
        paths = changed_paths(base, head)
        self.assertIn("crates/server/src/old.rs", paths)
        self.assertIn("docs/renamed.md", paths)
        self.assertIn("docs/spaces and\nnewlines.md", paths)
        self.assertTrue(classify(paths)["server"])
        self.run_git("rm", "docs/renamed.md")
        deleted = self.commit("README.md", "delete a page")
        self.assertIn("docs/renamed.md", changed_paths(head, deleted))

    def test_intervening_docs_do_not_drop_a_validated_server_delivery(self):
        server = self.commit("crates/server/src/main.rs", "server v1")
        docs = self.commit("docs/index.md", "docs")
        self.assertTrue(delivery_is_current("server_delivery", server, docs))
        newer = self.commit("crates/server/src/main.rs", "server v2")
        self.assertFalse(delivery_is_current("server_delivery", server, newer))
        self.assertTrue(delivery_is_current("site_delivery", docs, newer))
        self.assertTrue(delivery_is_current("server_delivery", newer, newer))

    def test_observability_delivery_rejects_newer_configuration_but_not_docs(self):
        first = self.commit("deploy/observability/prometheus/rules.yml", "rules v1")
        docs = self.commit("deploy/observability/README.md", "docs")
        self.assertTrue(delivery_is_current("observability_delivery", first, docs))
        latest = self.commit("deploy/observability/prometheus/rules.yml", "rules v2")
        self.assertFalse(delivery_is_current("observability_delivery", first, latest))

    def test_force_pushed_away_commits_are_not_deployed(self):
        self.run_git("checkout", "-qb", "old")
        old = self.commit("docs/old.md", "old")
        self.run_git("checkout", "-q", "main")
        latest = self.commit("docs/new.md", "new")
        with self.assertRaises(subprocess.CalledProcessError):
            delivery_is_current("server_delivery", old, latest)


if __name__ == "__main__":
    unittest.main()
