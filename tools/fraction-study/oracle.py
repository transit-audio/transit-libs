"""Independent exact prefixes and compositions. No production row data."""
from bisect import bisect_right
from fractions import Fraction as Q
from struct import unpack

G = 1 << 70
OLD = [(0, 144), (1, 120)]
NEW = [(0, 144), (1, 30)]
SETS = [
    (48000, OLD, NEW),
    (48000, [(0, 120)], [(0, 144)]),
    (8000, [(0, 1000), (3, 5), (9, 67.2)], OLD),
    (768000, [(0, 5), (5, 1000), (12, 120.1)], NEW),
    (44100, [(0, 120.1), (33, Q(60_000_000, 500001)), (456, Q(6711, 100))], OLD),
    (48000, [(0, 144)], [(0, 144), (2, 144)]),
    (48000, [(0, 120.1)], [(0, 134.7)]),
    (48000, [(0, 72), (1, 120)], [(0, 72), (1, 48)]),
    (8000, [(0, 1000)], [(0, 1000)]),
    (767999, [(0, 5.000000000000001), (1, 999.9999999999999)],
     [(0, 999.9999999999999), (2, 5.000000000000001)]),
]

def prepare(hz, events):
    ticks = [t for t, _ in events]
    slopes = [Q(hz, 16) / Q(b) for _, b in events]
    frames = [Q(0)]
    for i, t in enumerate(ticks[1:]):
        frames.append(frames[-1] + (t - ticks[i]) * slopes[i])

    def project(x, inverse=False):
        src, dst = (frames, ticks) if inverse else (ticks, frames)
        i = max(0, bisect_right(src, x)-1)
        delta = x-src[i]
        return dst[i] + (delta/slopes[i] if inverse else delta*slopes[i])
    return project


def nearest(x):
    return (-1 if x < 0 else 1) * int(abs(x) + Q(1, 2))


def verify(path):
    maps = [(prepare(hz, a), prepare(hz, b)) for hz, a, b in SETS]
    maximum = {}
    misses = {}
    last = {}
    counts = {}
    with path.open(encoding="ascii") as stream:
        for line in stream:
            idx, op, raw, code, rounded = line.split()
            i, n, c, placement = map(int, (idx, raw, code, rounded))
            x = Q(n, G)
            if op == "p":
                pulse, = unpack(">d", n.to_bytes(8, "big"))
                y = Q(pulse)*40*Q(3000, 135)
            elif op == "e":
                y = x*16*Q(5.000000000000001)/767999
            elif op == "w":
                y = (1 << 39) + Q(275*(n//2)+125*(n%2), 6)
            else:
                a, b = maps[i]
                y = a(x) if op == "f" else a(x, True)
                if op == "x":
                    y = b(y)
            delta = abs(Q(c, 2*G) - y)
            maximum[op] = max(maximum.get(op, 0), delta)
            counts[op] = counts.get(op, 0) + 1
            assert placement == nearest(Q(c, 2*G))
            if op in ("f", "i", "w", "x", "e"):
                v = y*G
                assert c == 2*int(v//1) + (v.denominator != 1), line
            if op in ("f", "i", "x"):
                key = i, op
                if key in last:
                    prev, value = last[key]
                    assert n >= prev and c >= value and (n != prev or c == value), line
                last[key] = n, c
            if placement != nearest(y):
                assert op == "x", line
                misses.setdefault(i, []).append((x, y, placement))
    for op in sorted(maximum):
        print(op, counts[op], "max error", float(maximum[op]))
    for i, examples in misses.items():
        print("cross-revision placement disagreements", i, len(examples), examples[:1])
    assert counts["w"] == 96_001 and len(counts) == 6
    assert max(maximum.values()) < Q(1, 256)
    assert not misses, misses


def phase(z):
    twice = z*2
    return 2*(twice//1) + (twice.denominator != 1)


def write_pairs(tmp):
    # Reproduce the rejected approach even with an unrounded intermediate.
    # Two independent phase representatives need not cancel at a joint tie.
    start = Q(125, 3)*G
    floor = start//1
    a = floor + Q(phase(start-floor), 4)
    b = floor + Q(phase(2*(start-floor)), 8)
    wrong = b + (42*G-a)*Q(5, 2)
    assert nearest(wrong/G) == 42
    assert nearest((start + (42*G-start)*Q(5, 2))/G) == 43

    # Off-thread exact reference preparation. Traverse the union directly.
    # Validation instead composes the two independent reference functions.
    for i, (hz, old, new) in enumerate(SETS):
        rows = []
        a = b = Q(0)
        last = 0
        left, right = dict(old), dict(new)
        u = v = Q(0)
        for tick in sorted(left.keys() | right.keys()):
            a += (tick-last)*u*G
            b += (tick-last)*v*G
            last = tick
            if tick in left:
                u = Q(hz, 16)/Q(left[tick])
            if tick in right:
                v = Q(hz, 16)/Q(right[tick])
            ratio = v/u
            p, q = ratio.as_integer_ratio()
            x, y = -(-a//1), -(-b//1)
            c = phase(q*(b-y)-p*(a-x))
            rows.append(f"{x} {y} {p} {q} {c}\n")
        (tmp / f"pair{i}").write_text("".join(rows), encoding="ascii")
