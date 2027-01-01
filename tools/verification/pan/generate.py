"""Generate reference words using only standard-library decimal arithmetic."""
from decimal import Decimal as D, getcontext
from pathlib import Path
import struct
import hashlib
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
getcontext().prec = 90


def atan_inverse(n):
    x = D(1) / n
    return sum((-1)**i * x**(2*i+1) / (2*i+1) for i in range(80))


QUARTER = 4 * atan_inverse(5) - atan_inverse(239)


def bits(value):
    if value == 0:
        return 0
    exponent = 0
    while value < 1:
        value *= 2
        exponent -= 1
    return ((126 + exponent) << 23) + round(value * (1 << 23))


def sine(x):
    term = total = x
    for i in range(1, 50):
        term *= -x*x / ((2*i)*(2*i+1))
        total += term
    return total


def reference(word, exponents):
    p = D(struct.unpack(">f", word.to_bytes(4, "big"))[0])
    gains = [sine((1+sign*p)*QUARTER) for sign in (-1, 1)]
    return [word] + [bits(g**e) for e in exponents for g in gains]


def fingerprint(rows, start):
    state = 0xcbf29ce484222325
    for law in range(start, start+3):
        for row in rows:
            for word in row[1+2*law:3+2*law]:
                for byte in word.to_bytes(4, "little"):
                    state = ((state ^ byte)*0x100000001b3) % 2**64
    return state


def generate():
    exponents = [D(1)] + [D(db)/divisor for divisor in (D("3.0103"), 10*D(2).log10())
                          for db in (3, "4.5", 6)]
    rows = [reference(int.from_bytes(struct.pack(">f", k/100), "big"), exponents)
            for k in range(-99, 100)]
    assert fingerprint(rows, 1) == 0x1648bbb3a5ab5229
    assert fingerprint(rows, 4) == 0xff01792cd00a38e5
    grid = "".join(
        f"{label} {k} {k/100:.2f} {row[0]:08x} {row[i]:08x} {row[i+1]:08x}\n"
        for i, label in [(9, "-3.0"), (11, "-4.5"), (13, "-6.0")]
        for k, row in enumerate(rows, -99))
    assert hashlib.sha256(grid.encode("ascii")).hexdigest() == (
        "dffb4db6e2cb34ae9b5b7bf7fb4b9ed0a845f2c6525a4d58c5510bf1f3edccc5")
    fixture = ROOT / "crates/audio/pan/tests/exact.txt"
    if "--check" in sys.argv:
        assert fixture.read_text(encoding="ascii") == grid
    else:
        fixture.write_bytes(grid.encode("ascii"))
    state = 113
    for i in range(512):
        state = (1664525*state + 1013904223) % 2**32
        word = (state % 0x3f800000 if i % 2 else 0x3f7fffff - i//2)
        rows.append(reference(word, exponents))
    data = "".join(" ".join(f"{x:08x}" for x in row) + "\n" for row in rows)
    path = HERE / "words.txt"
    if "--check" in sys.argv:
        assert path.read_text(encoding="ascii") == data
    else:
        path.write_bytes(data.encode("ascii"))


if __name__ == "__main__":
    generate()
