"""Exercise GitHub release finalization offline; never contact GitHub."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import textwrap
import unittest


TAG = "release-2026-12-02-0123456789ab"


class ReleaseWorkflowTests(unittest.TestCase):
    def finalize(self, state, upload_status=0):
        workflow = (Path(__file__).resolve().parents[1] / ".github/workflows/release.yml").read_text()
        step = workflow.split("      - name: Publish GitHub release\n", 1)[1].split("\n      - name:", 1)[0]
        script = textwrap.dedent(step.split("        run: |\n", 1)[1])
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "dist").mkdir()
            (root / "dist/verification.md").write_text(
                "| Crate | Version | Result |\n| `xgpui-luma` | 1.0.2 | published-verified |\n"
            )
            mock = root / "gh"
            mock.write_text("#!/usr/bin/env python3\n" + textwrap.dedent('''\
                import json, os, sys
                args = sys.argv[1:]
                with open("calls.jsonl", "a") as log:
                    log.write(json.dumps(args) + "\\n")
                if args[:2] == ["release", "view"]:
                    if os.environ["RELEASE_STATE"] == "missing":
                        sys.exit(1)
                    if "isDraft" in " ".join(args):
                        print("true" if os.environ["RELEASE_STATE"] == "draft" else "false")
                    elif "body" in " ".join(args):
                        print("Reviewed notes")
                if args[:2] == ["release", "upload"]:
                    sys.exit(int(os.environ["UPLOAD_STATUS"]))
            '''))
            mock.chmod(0o755)
            result = subprocess.run(["bash", "-c", script], cwd=root, capture_output=True, text=True, env={
                **os.environ, "PATH": str(root) + os.pathsep + os.environ["PATH"],
                "TAG": "release-2026-12-02-0123456789ab", "VERSION": "1.0.2", "RELEASE_STATE": state,
                "UPLOAD_STATUS": str(upload_status),
            })
            calls = [json.loads(line) for line in (root / "calls.jsonl").read_text().splitlines()]
            notes = (root / "dist/release-notes.md").read_text() if (root / "dist/release-notes.md").exists() else ""
            return result, calls, notes

    def test_existing_draft_keeps_notes_adds_table_and_publishes_after_upload(self):
        result, calls, notes = self.finalize("draft")
        self.assertEqual(result.returncode, 0, result.stderr)
        edit = calls[-1]
        kinds = [call[1] for call in calls]
        self.assertLess(kinds.index("upload"), kinds.index("edit"))
        self.assertEqual(edit[:3], ["release", "edit", TAG])
        self.assertIn("--draft=false", edit)
        self.assertIn("--verify-tag", edit)
        self.assertTrue(notes.startswith("Reviewed notes"))
        self.assertIn("| `xgpui-luma` | 1.0.2 | published-verified |", notes)
        self.assertFalse(any("--generate-notes" in call or call[:2] == ["release", "create"] for call in calls))

    def test_upload_failure_leaves_draft_unpublished(self):
        result, calls, _ = self.finalize("draft", upload_status=1)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(any(call[:2] == ["release", "edit"] for call in calls))

    def test_published_release_only_uploads_assets(self):
        result, calls, _ = self.finalize("published")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(calls[-1][:2], ["release", "upload"])

    def test_missing_draft_fails_without_creating_a_release(self):
        result, calls, _ = self.finalize("missing")
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(any(call[:2] in (["release", "create"], ["release", "upload"]) for call in calls))

    def test_step_scripts_stay_inside_their_yaml_blocks(self):
        # A stray column-0 line in a `run: |` block makes GitHub reject the whole file.
        workflow = (Path(__file__).resolve().parents[1] / ".github/workflows/release.yml").read_text()
        steps = workflow.split("    steps:\n", 1)[1]
        stray = [line for line in steps.splitlines() if line.strip() and not line.startswith("      ")]
        self.assertEqual(stray, [])

    def test_workflow_requires_pre_created_tag_and_creates_none(self):
        workflow = (Path(__file__).resolve().parents[1] / ".github/workflows/release.yml").read_text()
        self.assertIn("release-[0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9a-f]{12}", workflow)
        self.assertIn('"publish $commit"', workflow)
        self.assertNotIn("git tag ", workflow)
        self.assertNotIn("git push origin", workflow)


if __name__ == "__main__":
    unittest.main()
