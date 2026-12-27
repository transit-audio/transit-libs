"""Compare single stages with the workspace traversal or the grouped experiment."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from measure import timed_run
from run import HERE, ROOT, libraries, run


def single_stages(source, grouped=False):
    # Restore only the traversal from 66c0881. Share the production butterfly
    # and all table, bit reversal, scaling and real-transform code.
    start = source.index("    let mut h = 1;", source.index("fn complex<"))
    end = source.index("    if INV {", start)
    body = """        let half = len / 2;
        let stride = big / len;
        let mut start = 0;
        while start < m {
            for j in 0..half {
                let i = start + j;
                (x[i], x[i + half]) = butterfly::<T, INV>(x[i], x[i + half], table[j * stride]);
            }
            start += len;
        }
"""
    if grouped:
        body = "        grouped_stage::<T, INV>(table, x, len, big / len);\n"
        source += "\n" + (HERE / "grouped.rs").read_text(encoding="utf8")
    return (source[:start] + "    let mut len = 2;\n    while len <= m {\n"
            + body + "        len *= 2;\n    }\n" + source[end:])


def build(directory, avx2, grouped):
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
    candidate = single_stages(source, True) if grouped else source
    print("single stages vs", "grouped butterflies" if grouped else "paired stages", flush=True)
    for name, body in [("base", single_stages(source)), ("candidate", candidate)]:
        path = src / f"{name}.rs"
        path.write_text(body, encoding="utf8")
        lib = directory / f"lib{name}.rlib"
        run(*compiler, "--crate-type=lib", path, "-o", lib,
            "--extern", f"transit_math_portable={artifacts['transit_math_portable']}")
        deps.extend(["--extern", f"{name}={lib}"])
    exe = directory / ("fft.exe" if os.name == "nt" else "fft")
    run(*compiler, HERE / "fft.rs", "-Dwarnings", f"--emit=asm={directory / 'fft.s'},link={exe}", *deps)
    return exe


def qualify(directory, avx2, grouped):
    # Every package remains in the locked workspace, but only the temporary
    # FFT source changes. Never reuse the caller's target directory.
    for name in ("Cargo.toml", "Cargo.lock"):
        shutil.copyfile(ROOT / name, directory / name)
    shutil.copytree(ROOT / "crates", directory / "crates", ignore=shutil.ignore_patterns("target"))
    src = directory / "crates/math/fft/src/lib.rs"
    if grouped:
        src.write_text(single_stages(src.read_text(encoding="utf8"), True), encoding="utf8")
    env = os.environ.copy()
    for key in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET"):
        env.pop(key, None)
    if avx2:
        env["RUSTFLAGS"] = "-Ctarget-feature=+avx2"
    subprocess.run(["cargo", "test", "--release", "--locked", "-p", "transit-math-fft",
                    "--target-dir", directory / "target"], cwd=directory, check=True, env=env)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--grouped", action="store_true", help="compare the earlier single-stage grouping experiment")
    parser.add_argument("--avx2", action="store_true", help="only on a host supporting AVX2")
    parser.add_argument("--qualify", action="store_true", help="also run independent package checks")
    parser.add_argument("--save", type=Path, help="keep assembly and executable in a new directory")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        exe = build(Path(tmp), args.avx2, args.grouped)
        timed_run(exe)
        if args.save:
            args.save.mkdir()
            for artifact in (exe, Path(tmp) / "fft.s"):
                shutil.copyfile(artifact, args.save / artifact.name)
                shutil.copymode(artifact, args.save / artifact.name)
        if args.qualify:
            qualify(Path(tmp), args.avx2, args.grouped)
