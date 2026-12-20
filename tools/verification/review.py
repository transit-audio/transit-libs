"""Review the biquad pins using Python binary64 and explicit binary32 rounding."""
import math
from pathlib import Path
import struct


def encode(value):
    try:
        return struct.pack(">f", value).hex()
    except OverflowError:
        return "ff800000" if value < 0 else "7f800000"


def decode(word):
    return math.nan if word == "nan" else struct.unpack(">f", bytes.fromhex(word))[0]


def single(value):
    return decode(encode(value))


def clean(value):
    return value if math.isfinite(value) and abs(value) > single(1e-25) else 0.0


def review(rows):
    delays = [(0.0, 0.0)] * 8
    for frame in range(16):
        if frame == 12:
            delays = [(0.0, 0.0)] * 8
        if frame < 3:
            coefficients = (1, 1, 0, 0, 0)
        elif frame < 10:
            coefficients = (0.1, 0.2, 0.3, -0.7, 0.12)
        else:
            coefficients = (2, -0.6, 0.25, 0.375, -0.25)
        b0, b1, b2, a1, a2 = map(single, coefficients)
        for lane in range(8):
            key = f"biquad/frame={frame}/lane={lane}"
            fields = rows[frame * 8 + lane].split()
            if fields[0] != key:
                raise ValueError(f"expected {key}, found {fields[0]}")
            pins = dict(pair.split("=") for pair in fields[1:])
            x = decode(pins["input"])
            first, second = delays[lane]
            y = single(single(b0 * x) + first)
            if math.isfinite(y):
                difference = single(single(b1 * x) - single(a1 * y))
                first = clean(single(difference + second))
                second = clean(single(single(b2 * x) - single(a2 * y)))
            else:
                y = first = second = 0.0
            delays[lane] = first, second
            for field, value in (("output", y), ("first", first), ("second", second)):
                if encode(value) != pins[field]:
                    raise ValueError(f"{key} {field} reference={encode(value)} pin={pins[field]}")


if __name__ == "__main__":
    review(Path(__file__).with_name("observations.txt").read_text(encoding="ascii").splitlines())
    print("128 biquad outputs and delay pairs match the rounded Python reference")
