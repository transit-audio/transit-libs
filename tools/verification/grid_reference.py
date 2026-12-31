"""Offline comparison with exact per-change rational integration (ADR 0007)."""
from bisect import bisect_right
from fractions import Fraction as Q
from math import ceil, floor
from pathlib import Path
import struct
import subprocess
import sys

G = 1 << 70


def check(driver, hz, source):
    lines, ticks, frames, slopes = [], [], [], []
    for i in range(128):
        t = i*17
        # Increasing primes force long coprime denominator chains.
        p = (ticks[-1][1]+1 if i else 10007)
        while any(p % k == 0 for k in range(2, 1+int(p**0.5))):
            p += 1
        kind = i % 3 if source == 3 else source
        legacy = p / 100
        word = int.from_bytes(struct.pack(">d",legacy),"big")
        x, bpm = [(500000+i,Q(60000000,500000+i)),(p,Q(p,100)),(word,Q(legacy))][kind]
        lines.append(f"0 {t} {kind} {x}")
        frames.append(frames[-1]+17*slopes[-1] if i else Q(0))
        ticks.append((t,p))
        slopes.append(hz/(16*bpm))
    lines.append(f"1 {hz}")
    before = len(lines)
    starts = [t for t,_ in ticks]
    codes = set()
    for t,f in zip(starts,frames):
        codes.update([t*G-1,t*G,t*G+1])
        for s in range(floor(f)-2,ceil(f)+3):
            j = max(0,bisect_right(frames,s)-1)
            x = G*(starts[j]+(s-frames[j])/slopes[j])
            c = ceil(x)
            lines.append(f"2 {s} {c} {int(x==c)}")
            codes.update([c-1,c,c+1])
    for c in sorted(codes):
        t = Q(c,G)
        j = max(0,bisect_right(starts,t)-1)
        f = frames[j]+(t-starts[j])*slopes[j]
        nearest = (1 if f>=0 else -1)*floor(abs(f)+Q(1,2))
        lines.append(f"3 {c} {floor(f)} {ceil(f)} {nearest}")
    count = int(subprocess.check_output([driver],input="\n".join(lines)+"\n",text=True))
    if count != len(lines)-before:
        raise ValueError("incomplete replay")
    return count


if __name__ == "__main__":
    exe = Path(sys.argv[1]).resolve()
    print(sum(check(exe,hz,k) for hz in (8000,48000,768000) for k in range(4)),
          "grid comparisons passed")
