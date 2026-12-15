"""Regression cases for the verification workflow's package selection."""
import subprocess
import unittest
from unittest.mock import patch

from affected import affected, arguments, changes
from check import FFT, GAIN, PACKAGES, READER


class Selection(unittest.TestCase):
    def test_leaf_and_documentation(self):
        self.assertEqual(arguments(["crates/audio/resample/src/read.rs"]), f"-p {READER}")
        self.assertEqual(arguments(["crates/math/fft/README.md", "README.md"]), f"-p {FFT}")
        self.assertEqual(arguments(["docs/adr/0001-domains.md"]), "")

    def test_reverse_closure(self):
        self.assertEqual(arguments(["crates/math/portable/src/lib.rs"]), "--workspace")
        graph = {
            "nodes": [dict(id=name, name=name, workspace=True) for name in PACKAGES],
            "links": [dict(source=GAIN, target=FFT), dict(source=READER, target=GAIN)],
        }
        self.assertEqual(affected(["crates/audio/resample/NOTICE"], graph), {READER, GAIN, FFT})
        self.assertEqual(affected(["crates/math/fft/src/lib.rs"], graph), {FFT})

    def test_shared_or_unknown(self):
        for path in ["Cargo.lock", "crates/math/fft/Cargo.toml", "tools/check.py", "crates/new/lib.rs",
                     ".github/workflows/verify.yml", "crates/audio/README.md", "docs/architecture/dependencies.json"]:
            self.assertEqual(arguments([path]), "--workspace", path)
        for event, ref in [("push", "refs/heads/main"), ("push", "refs/tags/v1"),
                           ("workflow_dispatch", "refs/heads/example"), ("pull_request", "refs/pull/1/merge")]:
            self.assertEqual(arguments(changes(event, ref, None)), "--workspace")

    @patch("affected.subprocess.run")
    def test_rename_selects_both_packages(self, run):
        run.return_value = subprocess.CompletedProcess([], 0, b"crates/math/fft/old file\0crates/audio/gain/new file\0")
        for event, ref, base, spec in [("push", "refs/heads/work", None, "origin/main...HEAD"),
                                       ("pull_request", "refs/pull/1/merge", "abc", "abc..HEAD")]:
            self.assertEqual(arguments(changes(event, ref, base)), f"-p {GAIN} -p {FFT}")
            self.assertIn("--no-renames", run.call_args.args[0])
            self.assertIn(spec, run.call_args.args[0])
        run.return_value = subprocess.CompletedProcess([], 128)
        self.assertEqual(arguments(changes("push", "refs/heads/work", None)), "--workspace")


if __name__ == "__main__":
    unittest.main()
