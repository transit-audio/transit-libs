"""Temporary isolated-binary AIFF measurements. Run at the repository root."""
import csv
import os
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import tempfile

BASE = "a2f1384579176b91dc8f288db8ca8cfcf1e0f01e"
HEAD = "34580a21b0d435881f730a9bd90c0f90febb3c5f"
SRC = "crates/audio/file-aiff/src"
RUST = ["rustc", "--edition", "2024", "-O", "-C", "overflow-checks=yes"]


def run(*args):
    return subprocess.check_output(args, text=True)


def main(tmp):
    print(platform.platform(), run("rustc", "-vV"), flush=True)
    if len(sys.argv) > 1 and platform.machine().lower() != sys.argv[1]:
        raise RuntimeError("unexpected native architecture")
    keys = ["baseline", "control", "candidate"]
    shared = []
    for key, rev in zip(keys, [BASE, BASE, HEAD]):
        root = tmp / key
        root.mkdir()
        for path in run("git", "ls-tree", "-r", "--name-only", rev, SRC).splitlines():
            dest = root / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(subprocess.check_output(["git", "show", rev + ":" + path]))
        lib = root / "libaiff.rlib"
        run(*RUST, "--crate-name", "aiff", "--crate-type", "rlib",
            root / SRC / "lib.rs", "-o", lib)
        run(*RUST, "--crate-name", key, "tools/aiff-native.rs",
            "--extern", f"aiff={lib}", "-o", root / ("probe.exe" if os.name == "nt" else "probe"))
        linked = root / f"lib{key}.rlib"
        run(*RUST, "--crate-name", key, "--crate-type", "rlib",
            root / SRC / "lib.rs", "-o", linked)
        shared.extend(["--extern", f"{key}={linked}"])
    combined = tmp / ("shared.exe" if os.name == "nt" else "shared")
    run(*RUST, "tools/aiff-combined.rs", *shared, "-o", combined)
    rows = {}
    for i in range(6):
        print("round", i, "load averages", getattr(os, "getloadavg", lambda: None)(),
              "logical CPUs", os.cpu_count(), "unpinned", flush=True)
        for key in keys[i % 3:] + keys[:i % 3]:
            exe = tmp / key / ("probe.exe" if os.name == "nt" else "probe")
            output = run(exe)
            output += "".join("linked-" + line + "\n"
                              for line in run(combined, key).splitlines())
            for case, low, q1, med, q3 in csv.reader(output.splitlines()):
                print("raw", i, key, case, low, q1, med, q3)
                rows.setdefault(case, {}).setdefault(key, []).append(float(med))
    if len(rows) != 68:
        raise RuntimeError("incomplete workload")
    print("ns/sample, median of six 15-pass medians. Raw columns minimum Q1 median Q3")
    print("case baseline control candidate control/base candidate/base")
    for case, series in rows.items():
        if any(len(series[k]) != 6 for k in keys):
            raise RuntimeError(case)
        a, b, c = [statistics.median(series[k]) for k in keys]
        print("summary", case, *(round(v, 5) for v in (a, b, c, b / a, c / a)))


with tempfile.TemporaryDirectory() as folder:
    main(Path(folder))
