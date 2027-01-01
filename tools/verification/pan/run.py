"""Build a native-only probe outside the production dependency graph."""
import json
import os
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]


def run(*args, **options):
    return subprocess.run(args, cwd=ROOT, text=True, check=True, **options)


def probe(feature, mode):
    target = ROOT / "target" / "pan-check" / feature
    env = os.environ.copy()
    flags = [] if feature == "baseline" else ["-C", "target-feature=" + feature]
    env["RUSTFLAGS"] = " ".join(flags)
    result = run("cargo", "build", "--locked", "--release", "--target-dir", target,
                 "-p", "transit-audio-pan", "-p", "transit-audio-gain",
                 "--message-format=json", env=env, stdout=subprocess.PIPE)
    deps = {}
    for record in map(json.loads, result.stdout.splitlines()):
        if record["reason"] == "compiler-artifact":
            for filename in record["filenames"]:
                if filename.endswith(".rlib"):
                    deps[record["target"]["name"]] = filename
    binary = target / ("probe.exe" if os.name == "nt" else "probe")
    args = ["rustc", "--edition=2024", "-O", *flags, HERE / "main.rs", "-o", binary]
    # Cargo may separate direct and transitive artifacts by build directory.
    for parent in sorted({Path(path).parent for path in deps.values()}):
        args.extend(["-L", f"dependency={parent}"])
    for name in ("transit_math_portable", "transit_audio_pan", "transit_audio_gain"):
        args.extend(["--extern", f"{name}={deps[name]}"])
    run(*args)
    print("pan configuration", feature, flush=True)
    run(binary, mode)


if __name__ == "__main__":
    run("rustc", "-vV")
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    probe("baseline", mode)
    native = run("rustc", "--print", "cfg", "-C", "target-cpu=native",
                 stdout=subprocess.PIPE).stdout
    if mode == "full" and 'target_feature="fma"' in native:
        probe("+fma", mode)
