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
refill = sys.argv[2:] == ["refill"]
if (len(sys.argv) != 2 and not refill) or machine != sys.argv[1]:
    raise RuntimeError(f"unexpected architecture {machine}")
print(platform.platform(), run("rustc", "-vV"), flush=True)
flags = ["rustc", "--edition", "2024", "-O", "-C", "overflow-checks=yes"]
with tempfile.TemporaryDirectory() as tmp:
    lib = Path(tmp) / "libaiff.rlib"
    exe = Path(tmp) / ("trial.exe" if os.name == "nt" else "trial")
    run(*flags, "--crate-type", "rlib", "--crate-name", "aiff",
        "crates/audio/file-aiff/src/lib.rs", "-o", lib)
    args = ["--extern", f"aiff={lib}"]
    program = "planar"
    if refill:
        program = "refill"
        wav = Path(tmp) / "libwav.rlib"
        run(*flags, "--crate-type", "rlib", "--crate-name", "wav",
            "crates/audio/file-wav/src/lib.rs", "-o", wav)
        args.extend(["--extern", f"wav={wav}"])
    run(*flags, f"crates/audio/pcm/research/{program}.rs", *args, "-o", exe)
    for iteration in range(3):
        print("pass", iteration, "unpinned", os.cpu_count(),
              "load", getattr(os, "getloadavg", lambda: None)(), flush=True)
        rows = run(exe).splitlines()
        expected, fields = (100, 4) if refill else (364, 5)
        if len({tuple(row.split()[:fields]) for row in rows}) != expected or len(rows) != expected:
            raise RuntimeError("incomplete matrix")
        for line in rows:
            print(line)
