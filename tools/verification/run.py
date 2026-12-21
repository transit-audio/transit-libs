"""Build and run the same DSP observations on the native host. Python 3.10+."""
import argparse
import difflib
import json
import os
from pathlib import Path
import platform
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PINS = HERE / "observations.txt"
PACKAGES = ["transit-audio-" + name for name in ("biquad", "smoothing", "loudness", "resample", "pcm", "peak")]
PACKAGES.append("transit-time-device-clock")
FEATURES = {"x86_64": "+avx2,+fma", "aarch64": "+neon"}
PROOF = "packed frames=16 lanes=128 tails=7"


def run(*cmd, env=None):
    result = subprocess.run(cmd, cwd=ROOT, env=env, text=True, capture_output=True)
    if result.returncode:
        raise SystemExit(f"{cmd} failed ({result.returncode})\n{result.stdout[-1600:]}\n{result.stderr}")
    return result


def compare(expected, actual, label):
    left, right = expected.splitlines(), actual.splitlines()
    for i in range(max(len(left), len(right))):
        a = left[i] if i < len(left) else "<end>"
        b = right[i] if i < len(right) else "<end>"
        if a != b:
            diff = " ".join(difflib.ndiff(a.split(), b.split()))
            raise ValueError(f"{label} first divergence at record {i + 1}\n"
                             f"expected {a}\nactual   {b}\nfields   {diff}")


def proof(stderr):
    if stderr.strip() != PROOF:
        raise ValueError(f"missing or incomplete packed execution: {stderr!r}")


def controls():
    pin = "biquad/frame=0/lane=1 output=00000000 first=00000000\n"
    for check, message in [
        (lambda: compare(pin, pin.replace("first=0", "first=8"), "control"), "first=80000000"),
        (lambda: compare(pin, "", "control"), "<end>"),
        (lambda: proof(""), "incomplete"),
        (lambda: proof("packed frames=16 lanes=127 tails=7"), "incomplete"),
        (lambda: proof("packed frames=16 lanes=128 tails=6"), "incomplete"),
    ]:
        try:
            check()
        except ValueError as error:
            if message not in str(error):
                raise
        else:
            raise RuntimeError("negative control escaped detection")


def libraries(directory, host, profile, flags, *, extra_targets=()):
    # Keep dependency and harness compilation on identical target settings.
    env = os.environ.copy()
    for key in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET"):
        env.pop(key, None)
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    args = ["cargo", "build", "--lib", "--locked", "--message-format=json",
            "--target", host, "--target-dir", directory, *extra_targets]
    for package in PACKAGES:
        args.extend(["-p", package])
    if profile == "release":
        args.append("--release")
    artifacts = {}
    for line in run(*args, env=env).stdout.splitlines():
        record = json.loads(line)
        if record["reason"] == "compiler-artifact":
            for path in record["filenames"]:
                if path.endswith(".rlib"):
                    artifacts[record["target"]["name"]] = Path(path)
    # Cargo can put each transitive rlib in its own build directory.
    search = []
    for parent in sorted({path.parent for path in artifacts.values()}):
        search += ["-L", f"dependency={parent}"]
    return artifacts, search


def build(directory, host, profile, flags):
    artifacts, search = libraries(directory, host, profile, flags)
    exe = directory / ("trace.exe" if os.name == "nt" else "trace")
    command = ["rustc", "--edition=2024", "--target", host, HERE / "main.rs",
               "-Dwarnings", "-o", exe, *flags, *search]
    if flags:
        command += ["--cfg", "packed"]
    if profile == "release":
        command += ["-C", "opt-level=3"]
    for package in PACKAGES:
        name = package.replace("-", "_")
        command += ["--extern", f"{name}={artifacts[name]}"]
    run(*command)
    return exe


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expect", choices=FEATURES)
    parser.add_argument("--candidate", type=Path, help="write a separate baseline for manual review")
    args = parser.parse_args()
    controls()
    version = run("rustc", "-vV").stdout
    host = next(line.split()[1] for line in version.splitlines() if line.startswith("host:"))
    arch = host.split("-")[0]
    machine = platform.machine().lower()
    machine = {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    if arch != machine or arch not in FEATURES or (args.expect and arch != args.expect):
        raise SystemExit(f"host mismatch: {host}, machine={machine}, expected={args.expect}")
    if platform.system() == "Darwin":
        if run("sysctl", "-in", "sysctl.proc_translated").stdout.strip() == "1":
            raise SystemExit("translated execution is not native qualification")
    print(version.strip(), flush=True)
    pins = None if args.candidate else PINS.read_text(encoding="ascii")
    with tempfile.TemporaryDirectory() as tmp:
        for profile in ("debug", "release"):
            reference = None
            for mode, flags in [("baseline", []), ("packed", ["-C", "target-feature=" + FEATURES[arch]])]:
                label = f"{host} {profile} {mode}"
                exe = build(Path(tmp) / profile / mode, host, profile, flags)
                if not flags and run(exe, "--probe").stdout.strip() != arch:
                    raise SystemExit("native feature probe failed")
                result = run(exe)
                if flags:
                    proof(result.stderr)
                    compare(reference, result.stdout, label + " vs baseline")
                else:
                    reference = result.stdout
                if pins is None:
                    pins = result.stdout
                compare(pins, result.stdout, label + " vs fixture")
                print(label, *flags, len(result.stdout.splitlines()), "records", result.stderr.strip(), flush=True)
    if args.candidate:
        with args.candidate.open("x", encoding="ascii", newline="\n") as output:
            output.write(pins)


if __name__ == "__main__":
    main()
