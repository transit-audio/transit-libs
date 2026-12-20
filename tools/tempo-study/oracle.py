"""Check the Rust study against exact prefix sums, without retaining the whole map."""
from collections import deque
from fractions import Fraction as F
from itertools import groupby
from math import ceil
from pathlib import Path
import sys


def fixtures(name):
    if name == "single":
        yield F(120), 1
    elif name == "mixed":
        for i in range(128):
            yield (F(10_001 + i, 100), F(60_000_000, 500_001 + i), F(100 + i / 73))[i % 3], 960
    elif name == "ramp":
        for i in range(10_000):
            yield F(90 + 60 * (i / 10_000)), 480
    elif name == "complement":
        for second in (False, True):
            for q in range(4_194_305, 4_194_305 + 9998, 2):
                yield F(3000 * q, 2**27), q - 1 if second else 1
        yield F(120), 1
    elif name in ("decimal", "midi"):
        for i in range(10_000):
            yield (F(6001 + i, 100) if name == "decimal" else F(60_000_000, 400_000 + i)), 480
    elif name == "dense":
        for _ in range(10_001):
            yield F(1000), 1
    elif name in ("alternating", "edge"):
        if name == "edge":
            yield F(375, 4), 2**34
        for _ in range(5000):
            yield F(144), 1
            yield F(120), 1
    else:
        raise ValueError(name)


def rounded(n, d):
    # Use magnitude first, independently of the signed Euclidean Rust path.
    mag, r = divmod(abs(n), d)
    hi = mag + bool(r)
    near = mag + (2 * r >= d)
    return [-hi, -mag, -near] if n < 0 else [mag, hi, near]


def check(name, window, entry):
    tick, start, _, values = entry
    result = []
    for offset in (-1, 0, 1):
        t = tick + offset
        n = ceil(start) + offset
        # At least 1/2 frame per tick. Four neighbors on each side suffice.
        a, s, slope, _ = next((r for r in reversed(window) if r[0] <= t), window[0])
        p, q = slope.as_integer_ratio()
        result.extend(rounded(s.numerator * q + (t-a) * p * s.denominator, s.denominator * q))
        a, s, slope, _ = next((r for r in reversed(window) if r[1] <= n), window[0])
        p, q = slope.as_integer_ratio()
        result.extend(rounded(a * p * s.denominator + (n * s.denominator - s.numerator) * q,
                              s.denominator * p))
    assert result == values, (name, tick, result, values)


def validate(path):
    names = []
    total = 0
    with Path(path).open(encoding="ascii") as stream:
        for name, lines in groupby(stream, lambda line: line.split()[0]):
            names.append(name)
            hz = 8000 if name == "dense" else 48_000
            tick, start = 0, F(0)
            window = deque(maxlen=9)
            pending = deque()
            for line, (bpm, length) in zip(lines, fixtures(name), strict=True):
                t, p, q, intercept, due, *values = map(int, line.split()[1:])
                slope = F(hz * 60, 960) / bpm
                assert (t, p, q, due) == (tick, *slope.as_integer_ratio(), ceil(start)), (name, tick)
                z, rem = divmod(2 * q * start.numerator, start.denominator)
                assert intercept == 2 * z + bool(rem) - 4 * p * tick, (name, tick)
                window.append((tick, start, slope, values))
                pending.append(window[-1])
                if len(pending) == 5:
                    check(name, window, pending.popleft())
                start += slope * length
                tick += length
                total += 1
            for entry in pending:
                check(name, window, entry)
    assert sorted(names) == sorted("single mixed ramp decimal midi alternating dense edge complement".split())
    print(f"Verified {total:,} starts and {6*total:,} bidirectional queries with three rounding rules")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Assertions required")
    validate(sys.argv[1])
