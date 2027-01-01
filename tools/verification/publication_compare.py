"""Native comparison with the last all-SC single-attempt interface."""
from pathlib import Path
import subprocess
import re
import sys

from publication_lowering import LIB, OUT, PROBE, ROOT, run

BASE = "a8ef0c5e0eaaec3ced9ebe4094361356204a4793"


def compare(target):
    host = run("rustc", "-vV").split("host: ")[1].splitlines()[0]
    dump = Path(run("rustc", "--print", "sysroot").strip()) / "lib/rustlib" / host / "bin" / (
        "llvm-objdump.exe" if sys.platform == "win32" else "llvm-objdump")
    print(host, target)
    base = OUT / target / "comparison"
    source = base / "prior/src"
    source.mkdir(exist_ok=True, parents=True)
    for file in ("lib.rs", "protocol.rs", "../README.md"):
        path = (LIB.parent / file).resolve().relative_to(ROOT).as_posix()
        (source / file).write_bytes(subprocess.check_output(["git", "show", f"{BASE}:{path}"]))
    for arc in (False, True):
        for prior in (True, False):
            tag = ("arc" if arc else "default") + ("-prior" if prior else "-new")
            folder = base / tag
            folder.mkdir(exist_ok=True)
            lib, obj = folder / "libtransit_realtime_publish.rlib", folder / "reader.o"
            common = ["rustc", "--edition=2024", "--target", target, "-O", "-Csymbol-mangling-version=v0"]
            run(*common, "--crate-type=rlib", "--crate-name=transit_realtime_publish",
                *(["--cfg", 'feature="arc"'] if arc else []), source / "lib.rs" if prior else LIB, "-o", lib)
            run(*common, "--crate-type=lib", "--extern", f"transit_realtime_publish={lib}",
                *([] if prior else ["--cfg", "detail"]), "--emit=obj", PROBE, "-o", obj)
            asm = run(dump, "-drt", "--no-show-raw-insn", obj)
            # Mach-O can print the section label instead of the first global.
            first = re.search(r"(?m)^0+ g\s+F __TEXT,__text (\S+)$", asm)
            if first:
                asm = asm.replace("<ltmp0>:", f"<{first[1]}>:")
            (folder / "dump.txt").write_text(asm, encoding="utf8")
            for symbol in ["snapshot_read", "snapshot_write"] + ([] if prior else ["snapshot_observe"]):
                match = re.search(rf"(?m)^[0-9a-f]+ <[^>]*{symbol}[^>]*>:\n((?:[ \t].*\n)+)", asm)
                if not match:
                    raise ValueError((target, tag, symbol))
                body = match[1]
                # Compare the instruction stream without addresses and relocation labels.
                normalized = re.sub(r"(?m)^\s*[a-f0-9]+:\s*|0x[a-f0-9]+ <.*?>", "", body)
                (folder / symbol).write_text(normalized, encoding="utf8")
                if not prior and symbol != "snapshot_observe":
                    before = base / tag.replace("-new", "-prior") / symbol
                    print(tag, symbol, "same instructions:", before.read_text(encoding="utf8") == normalized)
                print(tag, symbol, body, sep="\n")
                if re.search(r"\b(?:callq?|bl|blr)\b|observe_with|publish_with", body):
                    raise ValueError("unexpected call or hook in " + symbol)


if __name__ == "__main__":
    compare(sys.argv[1] if len(sys.argv) > 1 else run("rustc", "-vV").split("host: ")[1].splitlines()[0])
