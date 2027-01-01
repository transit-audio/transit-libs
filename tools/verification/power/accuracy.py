"""Independent real-value comparison for one matching native trace."""
from collections import defaultdict
from decimal import Decimal as D, getcontext
from functools import lru_cache
import math
import struct
import sys

getcontext().prec = 68
ln2 = D(2).ln()
ln10 = D(10).ln()


def number(word):
    return D.from_float(struct.unpack(">f", bytes.fromhex(word))[0])


@lru_cache(None)
def target(k, x, y):
    if k == 0:
        return (x * ln2).exp()
    if k == 1:
        return x.ln() / ln2
    if k == 2:
        return (x * ln10 / 20).exp()
    if k == 3:
        return (x * ln2 / 12).exp()
    return x ** [y, number("3f333333"), D(".25"), 2, D(".5"), D("1.5"), 3][k-4]


def nearest(z):
    # Adjust for possible double rounding at the binary32 midpoint.
    guess = int.from_bytes(struct.pack(">f", abs(float(z))), "big")
    return min(range(max(0, guess-1), guess+2),
               key=lambda b: (abs(number(f"{b:08x}") - abs(z)), b % 2))


def report(path):
    rows = defaultdict(list)
    ramps = defaultdict(list)
    with open(path, encoding="ascii") as stream:
        for line in stream:
            a, b, i, *words = line.split()
            k, t, index = map(int, (a, b, i))
            if k == 11:
                start, end = (number(struct.pack(">f", float(w)).hex()) for w in words[:2])
                size = int(words[2])
                exact = ((start + D((end-start)*index)/(size-1))*ln2).exp()
                ramps[t, size].append(abs(number(words[-1])/exact-1))
                continue
            if index < 400:
                continue
            x, y, z = map(number, words)
            ref = target(k, x, y)
            assert z.is_finite() and (ref == 0 or z*ref > 0), line
            rel = abs(z/ref-1) if ref else abs(z)
            unit = abs(z-ref)
            if k in (2, 3):
                unit = abs((z/ref).ln()) * (20/ln10 if k == 2 else 1200/ln2)
            ulps = abs(nearest(ref) - (int(words[2], 16) & 0x7fffffff))
            rows[k, t].append((rel, unit, ulps, index))
    assert len(rows) == 33 and all(len(r) == 7792 for r in rows.values())
    print("kernel tier rel50 rel95 rel99 relMax unit50 unit95 unit99 unitMax maxULP relWitness")
    for (k, t), r in sorted(rows.items()):
        stats = []
        for col in range(2):
            v = sorted(row[col] for row in r)
            stats.extend(f"{float(v[math.ceil(len(v)*q)-1]):.5g}" for q in (.5,.95,.99,1))
        print(k, t, *stats, max(row[2] for row in r), max(r)[3])
    for key, values in sorted(ramps.items()):
        print("ramp", *key, f"{max(values):.6e}")


if __name__ == "__main__":
    report(sys.argv[1])
