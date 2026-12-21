"""Compare the locked FFT with a grouped butterfly stage in a temporary copy."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from measure import timed_run
from run import HERE, ROOT, libraries, run


def substitute(source):
    start = source.index("        let half = len / 2;", source.index("fn complex<"))
    end = source.index("        len *= 2;", start)
    stage = (HERE / "grouped.rs").read_text(encoding="utf8")
    return (source[:start] + "        grouped_stage::<T, INV>(table, x, len, big / len);\n"
            + source[end:] + "\n" + stage)


def build(directory, avx2):
    version = run("rustc", "-vV").stdout
    host = next(line.split()[1] for line in version.splitlines() if line.startswith("host:"))
    if avx2 and not host.startswith("x86_64-"):
        raise SystemExit("AVX2 requires an x86-64 host")
    if avx2:
        guard = directory / "guard.rs"
        guard.write_text('fn main() { assert!(std::is_x86_feature_detected!("avx2"), "AVX2 unavailable"); }',
                         encoding="utf8")
        probe = directory / ("guard.exe" if os.name == "nt" else "guard")
        run("rustc", "--target", host, guard, "-o", probe)
        run(probe)
    flags = ["-Ctarget-feature=+avx2"] if avx2 else []
    print(version.strip(), flags, flush=True)
    artifacts, search = libraries(directory, host, "release", flags)
    compiler = ["rustc", "--edition=2024", "--target", host, "-O", "-Csymbol-mangling-version=v0",
                *flags, *search]
    fft = ROOT / "crates/math/fft"
    source = (fft / "src/lib.rs").read_text(encoding="utf8")
    (directory / "README.md").write_bytes((fft / "README.md").read_bytes())
    src = directory / "src"
    src.mkdir()
    deps = []
    for name, body in [("base", source), ("candidate", substitute(source))]:
        path = src / f"{name}.rs"
        path.write_text(body, encoding="utf8")
        lib = directory / f"lib{name}.rlib"
        run(*compiler, "--crate-type=lib", path, "-o", lib,
            "--extern", f"transit_math_portable={artifacts['transit_math_portable']}")
        deps.extend(["--extern", f"{name}={lib}"])
    exe = directory / ("fft.exe" if os.name == "nt" else "fft")
    run(*compiler, HERE / "fft.rs", "-Dwarnings", f"--emit=asm={directory / 'fft.s'},link={exe}", *deps)
    return exe


def qualify(directory, avx2):
    # Every package remains in the locked workspace, but only the temporary
    # FFT source changes. Never reuse the caller's target directory.
    for name in ("Cargo.toml", "Cargo.lock"):
        shutil.copyfile(ROOT / name, directory / name)
    shutil.copytree(ROOT / "crates", directory / "crates", ignore=shutil.ignore_patterns("target"))
    src = directory / "crates/math/fft/src/lib.rs"
    src.write_text(substitute(src.read_text(encoding="utf8")), encoding="utf8")
    env = os.environ.copy()
    for key in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET"):
        env.pop(key, None)
    if avx2:
        env["RUSTFLAGS"] = "-Ctarget-feature=+avx2"
    subprocess.run(["cargo", "test", "--release", "--locked", "-p", "transit-math-fft",
                    "--target-dir", directory / "target"], cwd=directory, check=True, env=env)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--avx2", action="store_true", help="only on a host supporting AVX2")
    parser.add_argument("--qualify", action="store_true", help="also run independent package checks")
    parser.add_argument("--save", type=Path, help="keep assembly and executable in a new directory")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        exe = build(Path(tmp), args.avx2)
        timed_run(exe)
        if args.save:
            args.save.mkdir()
            for artifact in (exe, Path(tmp) / "fft.s"):
                shutil.copyfile(artifact, args.save / artifact.name)
                shutil.copymode(artifact, args.save / artifact.name)
        if args.qualify:
            qualify(Path(tmp), args.avx2)
