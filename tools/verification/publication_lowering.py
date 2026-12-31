"""Build and disassemble representative native publication paths for review."""
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "target/publication-lowering"
PROBE = Path(__file__).with_name("publication_asm.rs")
LIB = ROOT / "crates/realtime/publish/src/lib.rs"


def run(*command):
    return subprocess.check_output(command, text=True)


def examine(target, profile, lse=False):
    folder = OUT / target / (profile + ("-lse" if lse else ""))
    folder.mkdir(parents=True, exist_ok=True)
    lib = folder / "libtransit_realtime_publish.rlib"
    obj = folder / "publication.o"
    common = ["rustc", "--edition=2024", "--target", target]
    if lse:
        common.extend(["-C", "target-feature=+lse"])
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
    helpers = sorted(set(re.findall(r"__aarch64_\w+", asm)))
    if helpers:
        print("UNQUALIFIED outlined operations", helpers)
    branches = re.compile(
        r"^\s*([0-9a-f]+):.*?\s(?:j[a-z]+|b(?:\.\w+)?|cbn?z|tbn?z)\s+.*?0x([0-9a-f]+)\s+<",
        re.MULTILINE)
    backward = [m.group(0)[:-1] for m in branches.finditer(asm)
                if int(m[2], 16) <= int(m[1], 16)]
    if backward:
        print("REVIEW potential loops", len(backward), "see backward.txt")
    (folder / "backward.txt").write_text("\n".join(backward), encoding="utf8")
    if lse and profile == "release" and (helpers or len(re.findall(r"\bcasal\b", asm)) < 2
                                          or re.search(r"\b(?:ldaxr|ldxr|stlxr|stxr)\b", asm)):
        raise ValueError("expected inline LSE compare-exchange for claim and close")
    print(target, profile, "inspect", folder / "dump.txt")


if __name__ == "__main__":
    if not shutil.which("llvm-objdump"):
        raise SystemExit("Install llvm-objdump first")
    info = run("rustc", "-vV")
    print(info)
    for triple in sys.argv[1:] or [info.split("host: ")[1].splitlines()[0]]:
        for mode in ("debug", "release"):
            examine(triple, mode)
            if triple == "aarch64-unknown-linux-gnu":
                examine(triple, mode, lse=True)
