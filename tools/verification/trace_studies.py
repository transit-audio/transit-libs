"""Optional Linux debugger check on the release binaries from the two studies."""
from pathlib import Path
import re
import sys

from run import run


def probe(exe, symbol):
    body = run("objdump", "-d", f"--disassemble={symbol}", exe).stdout
    start = int(re.search(r"(?m)^([0-9a-f]+) <", body)[1], 16)
    packed = r"(?:v?mulp[sd]\s|fmul\s+v\d+\.(?:4s|2d),)"
    if "positions" in symbol:
        packed = r"(?:v?mulps\s|fmul\s+v\d+\.4s,)"
    offsets = [int(m[1], 16) - start for m in re.finditer(
        rf"(?m)^\s*([0-9a-f]+):.*\b{packed}", body)]
    if not offsets:
        print(f"No packed multiply identified in {symbol}")
        return
    # Stop at the first reached packed operation in this function. The
    # compiler may emit multiple loops, only some of which execute.
    commands = [
        "set pagination off", "set print demangle off", "starti",
        *(f"break *{symbol}+{offset}" for offset in offsets),
        "continue", "x/i $pc", "si", "x/i $pc", "quit",
    ]
    trace = run("gdb", "-nx", "-batch", *(arg for c in commands for arg in ("-ex", c)), exe).stdout
    steps = [line for line in trace.splitlines() if line.startswith("=>")]
    if (len(steps) != 2 or symbol not in steps[0] or not re.search(packed, steps[0])
            or steps[0].split()[1] == steps[1].split()[1]):
        raise ValueError(f"execution unverified for {symbol}: {trace[-800:]}")
    print(*steps, sep="\n", flush=True)
    # Show surrounding instructions from the same binary. Use them to
    # distinguish coefficient evaluation and scaling from the hot loop.
    delta = int(re.search(r"\+(\d+)>", steps[0])[1])
    lines = body.splitlines()
    at = next(i for i, line in enumerate(lines) if line.strip().startswith(f"{start+delta:x}:"))
    print(*lines[max(0, at-6):at+15], sep="\n", flush=True)


if __name__ == "__main__":
    for name in sys.argv[1:]:
        binary = Path(name).resolve()
        symbols = re.findall(r"(?m)^\w+ t (\w*(?:9candidate7complex[df]Kb[01]_\w*|9positions5group))$",
                             run("nm", binary).stdout)
        if not symbols:
            raise ValueError(f"missing study symbols in {binary}")
        for item in symbols:
            probe(binary, item)
