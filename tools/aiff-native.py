"""Temporary isolated-binary AIFF measurements. Run at the repository root."""
import csv
import os
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import shutil
import hashlib
import tempfile

SRC = "crates/audio/file-aiff/src"
RUST = ["rustc", "--edition", "2024", "-O", "-C", "overflow-checks=yes"]


def run(*args):
    return subprocess.check_output(args, text=True)


def main(tmp):
    print(platform.platform(), run("rustc", "-vV"), flush=True)
    if len(sys.argv) > 1 and platform.machine().lower() != sys.argv[1]:
        raise RuntimeError("unexpected native architecture")
    keys = ["baseline", "control", "just16", "just32", "together"]
    shared = []
    for key in keys:
        root = tmp / key
        shutil.copytree(SRC, root / SRC)
        path = root / SRC / "read.rs"
        before = path.read_text()
        anchor = "            _ => out,"
        assert before.count(anchor) == 1
        parts = dict(baseline=[], control=[], just16=[16], just32=[32], together=[16,32])
        fragment = "".join(Path(f"tools/narrow{w}.rs").read_text() for w in parts[key])
        if parts[key]:
            pos = before.index("        let width = usize::from(self.layout.sample_bytes);",before.index("let remaining = match"))
            before = before[:pos] + Path("tools/remainder.rs").read_text() + "}\n"
        path.write_text(before.replace(anchor,fragment+anchor),newline="\n")
        run("rustfmt","--edition","2024","--config-path","rustfmt.toml",path)
        print(key,hashlib.sha256(path.read_text().encode()).hexdigest(),flush=True)
        lib = root / "libaiff.rlib"
        run(*RUST, "--crate-name", "aiff", "--crate-type", "rlib",
            root / SRC / "lib.rs", "-o", lib)
        run(*RUST, "--crate-name", key, "tools/aiff-native.rs",
            "--extern", f"aiff={lib}", "-o", root / ("probe.exe" if os.name == "nt" else "probe"))
        if key != "control":
            name = root / ("pins.exe" if os.name == "nt" else "pins")
            run(*RUST,"--test","crates/audio/file-aiff/tests/pins.rs","--extern",f"transit_audio_file_aiff={lib}","-o",name)
            result = run(name)
            assert "38 passed" in result and "0 failed" in result
            print(key,result.split("test result:")[-1].strip(),flush=True)
        linked = root / f"lib{key}.rlib"
        run(*RUST, "--crate-name", key, "--crate-type", "rlib",
            root / SRC / "lib.rs", "-o", linked)
        shared.extend(["--extern", f"{key}={linked}"])
    combined = tmp / ("shared.exe" if os.name == "nt" else "shared")
    run(*RUST, "tools/aiff-combined.rs", *shared, "-o", combined)
    cpu = max(os.sched_getaffinity(0))
    os.sched_setaffinity(0, {cpu})
    print("affinity",os.sched_getaffinity(0))
    rows = {}
    for i in range(10):
        print("round", i, "load averages", getattr(os, "getloadavg", lambda: None)(),
              "logical CPUs", os.cpu_count(), "pinned", flush=True)
        for key in (keys[i % 5:] + keys[:i % 5])[::1 if i < 5 else -1]:
            exe = tmp / key / ("probe.exe" if os.name == "nt" else "probe")
            output = run(exe)
            output += "".join("linked-" + line + "\n"
                              for line in run(combined, key).splitlines())
            for case, low, q1, med, q3 in csv.reader(output.splitlines()):
                print("raw", i, key, case, low, q1, med, q3)
                rows.setdefault(case, {}).setdefault(key, []).append(float(med))
    if len(rows) != 48:
        raise RuntimeError("incomplete workload")
    print("ns/sample, median of ten 15-pass medians. Raw columns minimum Q1 median Q3")
    print("case baseline control just16 just32 together")
    for case, series in rows.items():
        if any(len(series[k]) != 10 for k in keys):
            raise RuntimeError(case)
        print("summary", case, *[round(statistics.median(series[k]),5) for k in keys])


with tempfile.TemporaryDirectory() as folder:
    main(Path(folder))
