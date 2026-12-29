"""Exercise the CI planner and the separate pre-merge evidence check."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import ci_gate
import ci_plan


class Plan(unittest.TestCase):
    def test_matrix(self):
        for kind, hosts in (("verify", ["windows-latest", "ubuntu-latest", "macos-latest"]),
                            ("compare", ["windows-latest", "ubuntu-latest", "macos-latest",
                                         "ubuntu-24.04-arm"])):
            expected = {(host, rust) for host in hosts for rust in ("1.90.0", "stable")}

            def jobs(event, mode=""):
                _, rows = ci_plan.plan(kind, event, "", mode)
                result = {(j["os"], j["rust"]) for j in rows}
                self.assertEqual(len(rows), len(result))
                if kind == "compare":
                    for row in rows:
                        arm = row["os"] in ("macos-latest", "ubuntu-24.04-arm")
                        self.assertEqual(row["arch"], "aarch64" if arm else "x86_64")
                return result

            late = {("macos-latest", "1.90.0")}
            self.assertEqual(jobs("pull_request"), expected - late)
            self.assertEqual(jobs("workflow_dispatch", "macos-msrv"), late)
            self.assertEqual(jobs("workflow_dispatch", "full"), expected)
            self.assertEqual(jobs("push"), expected)
            with self.assertRaises(ValueError):
                jobs("workflow_dispatch", "typo")

    def test_paths(self):
        def git(*args):
            return subprocess.check_output(["git", *args], text=True).strip()

        def commit(*files):
            git("add", "--", *files)
            git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                "-c", "commit.gpgsign=false", "commit", "-qm", "fixture")
            return git("rev-parse", "HEAD")

        original = Path.cwd()
        with tempfile.TemporaryDirectory() as temp:
            try:
                os.chdir(temp)
                git("init", "-q")
                readme = Path("README.md")
                readme.write_text("input")
                base = commit(readme)
                allowed = Path("docs/architecture/engineering-guidance.md")
                allowed.parent.mkdir(parents=True)
                allowed.write_text("prose")
                tip = commit(allowed)
                self.assertTrue(ci_plan.prose_only(base))
                self.assertFalse(ci_plan.prose_only(tip))
                self.assertFalse(ci_plan.prose_only("0"*40))
                for kind in ("verify", "compare"):
                    for event in ("push", "pull_request"):
                        self.assertEqual(ci_plan.plan(kind, event, base, ""), ("prose", []))
                    self.assertTrue(ci_plan.plan(kind, "workflow_dispatch", base, "full")[1])
                readme.rename("docs/architecture/pcm-review.md")
                commit(readme, "docs/architecture/pcm-review.md")
                self.assertFalse(ci_plan.prose_only(tip))
                for name in ("crates/math/fft/README.md", "docs/architecture/dependencies.md",
                             "docs/adr/0004-verification.md", "Cargo.lock", "tools/check.py",
                             ".github/workflows/verify.yml", "docs/architecture/new.md"):
                    raw = allowed.as_posix().encode() + b"\0" + name.encode() + b"\0"
                    with patch("subprocess.check_output", return_value=raw):
                        self.assertFalse(ci_plan.prose_only(base))
            finally:
                os.chdir(original)

    def test_incomplete_and_mixed_diffs(self):
        report = b"docs/architecture/dsp-review.md\0"
        for files in (b"", report * 301 + b"crates/example/src/lib.rs\0",
                      report + b"docs/architecture/\xff.md\0",
                      report + b"other\nfile.md\0"):
            with patch("subprocess.check_output", return_value=files):
                self.assertFalse(ci_plan.prose_only("1" * 40))
        error = subprocess.CalledProcessError(128, "git diff")
        with patch("subprocess.check_output", side_effect=error):
            self.assertFalse(ci_plan.prose_only("1" * 40))

    def test_gate(self):
        tree = "a" * 40
        run = dict(event="workflow_dispatch", conclusion="success",
                   path=".github/workflows/verify.yml")
        step = dict(name=f"Evidence {tree} macos-msrv", conclusion="success")
        jobs = [dict(name="plan", conclusion="success", steps=[step]),
                dict(name="verify (macos-latest, 1.90.0)", conclusion="success")]
        self.assertEqual(ci_gate.coverage(tree, run, jobs), ("verify", "macos-msrv"))
        with self.assertRaises(ValueError):
            ci_gate.coverage(tree, run, [jobs[0], dict(jobs[1], name="verify (macos-15, 1.90.0)")])
        # Keep all other evidence valid so each status check stands alone.
        for status in ("failure", "skipped", "cancelled", None):
            with self.subTest(workflow=status), self.assertRaises(ValueError):
                ci_gate.coverage(tree, dict(run, conclusion=status), jobs)
            for index, job in enumerate(jobs):
                records = jobs.copy()
                records[index] = dict(job, conclusion=status)
                with self.subTest(job=job["name"], status=status), self.assertRaises(ValueError):
                    ci_gate.coverage(tree, run, records)
            marker = dict(step, conclusion=status)
            with self.subTest(evidence=status), self.assertRaises(ValueError):
                ci_gate.coverage(tree, run, [dict(jobs[0], steps=[marker]), jobs[1]])
        for revision, event, records in (("b"*40, run, jobs), (tree, run, jobs[:1]),
                                         (tree, dict(run, event="push"), jobs)):
            with self.assertRaises(ValueError):
                ci_gate.coverage(revision, event, records)
        kinds = ["verify", "compare"]
        ordinary = [(k, "pr") for k in kinds]
        late = [(k, "macos-msrv") for k in kinds]
        docs = [(k, "prose") for k in kinds]
        ci_gate.complete(ordinary + late, False)
        ci_gate.complete([(k, "full") for k in kinds], False)
        ci_gate.complete(docs, True)
        for partial in (ordinary, late, docs, ordinary + late[:1], ordinary[1:] + late):
            with self.assertRaises(ValueError):
                ci_gate.complete(partial, False)


if __name__ == "__main__":
    unittest.main()
