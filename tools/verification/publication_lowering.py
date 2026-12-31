"""Build and disassemble representative native publication paths for review."""
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "target/publication-lowering"
PROBE = Path(__file__).with_name("publication_asm.rs")
LIB = ROOT / "crates/realtime/publish/src/lib.rs"


def run(*command):
    return subprocess.check_output(command, text=True)


def examine(target, profile):
    folder = OUT / target / profile
    folder.mkdir(parents=True, exist_ok=True)
    lib = folder / "libtransit_realtime_publish.rlib"
    obj = folder / "publication.o"
    common = ["rustc", "--edition=2024", "--target", target]
    if profile == "release":
        common.append("-O")
    run(*common, "--crate-type=rlib", "--crate-name=transit_realtime_publish",
        LIB, "-o", lib)
    run(*common, "--crate-type=lib", "--extern", f"transit_realtime_publish={lib}",
        "--emit=obj", PROBE, "-o", obj)
    asm = run("llvm-objdump", "-drt", "--demangle", obj)
    (folder / "dump.txt").write_text(asm, encoding="utf8")
    for path in ("snapshot_read", "snapshot_write", "terminal_read",
                 "terminal_claim", "terminal_close"):
        if path not in asm:
            raise ValueError(f"missing {path} in {folder}")
    if "__atomic_" in asm or "__sync_" in asm:
        raise ValueError(f"atomic helper in {folder}")
    print(target, profile, "inspect", folder / "dump.txt")


if __name__ == "__main__":
    if not shutil.which("llvm-objdump"):
        raise SystemExit("Install llvm-objdump first")
    info = run("rustc", "-vV")
    print(info)
    for triple in sys.argv[1:] or [info.split("host: ")[1].splitlines()[0]]:
        for mode in ("debug", "release"):
            examine(triple, mode)
