"""Require shipping snapshot probes to match the pre-fixture revision."""
from pathlib import Path
import subprocess
import re
import sys

from publication_lowering import LIB, OUT, PROBE, ROOT, run

BASE = "2063838e6922b772e420f2321cc0f856bdf7fabc"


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
                "--cfg", "detail", "--emit=obj", PROBE, "-o", obj)
            if target == host:
                exe = folder / ("layout.exe" if sys.platform == "win32" else "layout")
                run(*common, "--test", "--extern", f"transit_realtime_publish={lib}",
                    "--cfg", "detail", PROBE, "-o", exe)
                output = run(exe, "--nocapture", "--exact", "snapshot_layout")
                rows = re.findall(r"width=(\d+) size=(\d+) align=(\d+)", output)
                if rows != [(str(n), str((n + 3) * 8), "8") for n in range(1, 20)]:
                    raise ValueError((target, tag, "unexpected layout", output))
                print(tag, len(rows), "layouts checked, width/size/alignment:", rows[11])
            asm = run(dump, "-drt", obj)
            # Mach-O can print the section label instead of the first global.
            first = re.search(r"(?m)^0+ g\s+F __TEXT,__text (\S+)$", asm)
            if first:
                asm = asm.replace("<ltmp0>:", f"<{first[1]}>:")
            (folder / "dump.txt").write_text(asm, encoding="utf8")
            for symbol in ["snapshot_read", "snapshot_write", "snapshot_observe", "snapshot_pair", "snapshot_retry"]:
                match = re.search(rf"(?m)^[0-9a-f]+ <[^>]*{symbol}[^>]*>:\n((?:[ \t].*\n)+)", asm)
                if not match:
                    raise ValueError((target, tag, symbol))
                body = match[1]
                # Preserve instruction bytes, offsets and branch targets. Ignore
                # only the disassembler's symbolic annotation of numeric targets.
                normalized = re.sub(r"(0x[a-f0-9]+) <[^>]+>", r"\1", body)
                (folder / symbol).write_text(normalized, encoding="utf8")
                if not prior:
                    before = base / tag.replace("-new", "-prior") / symbol
                    if before.read_text(encoding="utf8") != normalized:
                        raise ValueError((target, tag, symbol, "instructions differ"))
                    print(tag, symbol, "same instructions:", True)
                print(tag, symbol, body, sep="\n")
                if re.search(r"\b(?:callq?|bl|blr)\b|observe_with|publish_with|observe_hook|ReadPoint", body):
                    raise ValueError("unexpected call or hook in " + symbol)


if __name__ == "__main__":
    compare(sys.argv[1] if len(sys.argv) > 1 else run("rustc", "-vV").split("host: ")[1].splitlines()[0])
