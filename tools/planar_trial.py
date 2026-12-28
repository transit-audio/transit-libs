"""Run the non-shipping planar comparison from the repository root."""
from pathlib import Path
import os
import platform
import subprocess
import sys
import tempfile


def run(*args):
    return subprocess.check_output(args, text=True)


machine = platform.machine().lower()
if len(sys.argv) != 2 or machine != sys.argv[1]:
    raise RuntimeError(f"unexpected architecture {machine}")
print(platform.platform(), run("rustc", "-vV"), flush=True)
flags = ["rustc", "--edition", "2024", "-O", "-C", "overflow-checks=yes"]
with tempfile.TemporaryDirectory() as tmp:
    lib = Path(tmp) / "libaiff.rlib"
    exe = Path(tmp) / ("trial.exe" if os.name == "nt" else "trial")
    run(*flags, "--crate-type", "rlib", "--crate-name", "aiff",
        "crates/audio/file-aiff/src/lib.rs", "-o", lib)
    run(*flags, "crates/audio/pcm/research/planar.rs", "--extern", f"aiff={lib}", "-o", exe)
    for iteration in range(3):
        print("pass", iteration, "unpinned", os.cpu_count(),
              "load", getattr(os, "getloadavg", lambda: None)(), flush=True)
        rows = run(exe).splitlines()
        if len({tuple(row.split()[:5]) for row in rows}) != 364 or len(rows) != 364:
            raise RuntimeError("incomplete matrix")
        for line in rows:
            print(line)
