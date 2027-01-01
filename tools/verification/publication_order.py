"""Research only. Generate isolated store-order variants, never a Cargo feature."""
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from publication_lowering import LIB, PROBE, run

DRIVER = Path(__file__).with_suffix(".rs")


def variant(text, arm):
    begin = text.index("slot.sequence.store(next - 1, SeqCst);")
    end = text.index("Ok(next)", begin)
    stores = text[begin:end]
    for op in ("slot.present.store", "word.store", "slot.sequence.store"):
        if arm == "sc" or (op == "slot.sequence.store" and arm == "markers"):
            continue
        stores, count = re.subn(re.escape(op) + r"\((.*?), SeqCst\);",
                                op + r"(\1, core::sync::atomic::Ordering::Release);", stores)
        if count != (2 if op == "slot.sequence.store" else 1):
            raise ValueError(op)
    return text[:begin] + stores + text[end:]


def build(folder, arm, dump, host):
    folder.mkdir()
    src = folder / "src"
    src.mkdir()
    for path in (LIB, LIB.parent / "protocol.rs", LIB.parent.parent / "README.md"):
        text = path.read_text(encoding="utf8")
        if path.name == "protocol.rs":
            text = variant(text, arm)
        (folder / path.relative_to(LIB.parent.parent)).write_text(text, encoding="utf8")
    lib = folder / "libtransit_realtime_publish.rlib"
    exe = folder / ("trial.exe" if sys.platform == "win32" else "trial")
    rust = ["rustc", "--edition=2024", "-O", "-Dwarnings"]
    run(*rust, "--crate-type=rlib", "--crate-name=transit_realtime_publish", src / "lib.rs", "-o", lib)
    run(*rust, "--extern", f"candidate={lib}", DRIVER, "-o", exe)
    probe = folder / "probe.rs"
    probe.write_text(PROBE.read_text(encoding="utf8").replace("<2>", "<12>").replace(
        "Writer<2,", "Writer<12,").replace("u64; 2", "u64; 12"), encoding="utf8")
    obj = folder / "probe.o"
    run(*rust, "--crate-type=lib", "--emit=obj", "-Csymbol-mangling-version=v0",
        "--extern", f"transit_realtime_publish={lib}", probe, "-o", obj)
    asm = run(dump, "-drt", "--no-show-raw-insn", obj)
    match = re.search(r"(?m)^[0-9a-f]+ <[^>]*snapshot_write[^>]*>:\n((?:[ \t].*\n)+)", asm)
    if not match:
        raise ValueError("missing writer")
    body = match[1]
    print(arm, body, flush=True)
    if host.startswith("x86_64"):
        expected = {"sc": 15, "markers": 2, "release": 0}[arm]
        count = len(re.findall(r"\bxchgq?\b", body))
        if count != expected:
            raise ValueError((arm, count, expected))
    # Apple also emits the unscaled-immediate store-release form.
    elif host.startswith("aarch64") and len(re.findall(r"\b(?:stlr|stlur)\s+x\d+,", body)) != 15:
        raise ValueError("inspect AArch64 stores")
    return exe, re.sub(r"<[^>]*>", "", body)


if __name__ == "__main__":
    info = run("rustc", "-vV")
    print(info)
    host = info.split("host: ")[1].splitlines()[0]
    dump = Path(run("rustc", "--print", "sysroot").strip()) / "lib/rustlib" / host / "bin" / (
        "llvm-objdump.exe" if sys.platform == "win32" else "llvm-objdump")
    with tempfile.TemporaryDirectory() as temp:
        arms = ["sc", "markers", "release"]
        trials = {arm: build(Path(temp) / arm, arm, dump, host) for arm in arms}
        if host.startswith("aarch64") and len({body for _, body in trials.values()}) != 1:
            raise ValueError("AArch64 publication instructions differ across arms")
        for rotation in range(3):
            for arm in arms[rotation:] + arms[:rotation]:
                print("order trial", rotation, arm, flush=True)
                subprocess.run([trials[arm][0]], check=True)
