"""Independent integer boundary checks for docs/migrations/timecode.md.

This models the source expressions at Transit 0882a216. It does not import
or execute Transit. Run with python tools/timecode_vectors.py.
"""
from fractions import Fraction
from math import ceil, floor
import unittest


MIN = -(1 << 63)
MAX = (1 << 63) - 1
SAMPLE_RATES = (8_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000, 768_000)
# Drop and non-drop labels share the same physical frame cadence.
CADENCES = tuple(map(Fraction, (24, 25, 30, 48, 50, 60, 100, 120))) + tuple(
    Fraction(n, 1_001) for n in (24_000, 30_000, 48_000, 60_000, 120_000)
)


def source_sample(frame, hz, rate):
    """Model the positive half-frame numerator bias and Rust truncation."""
    n = rate.numerator
    value = frame * hz * rate.denominator + n // 2
    result = abs(value) // n
    return max(MIN, -result) if value < 0 else min(MAX, result)


def first_sample(frame, hz, rate):
    sample = ceil(Fraction(frame * hz, 1) / rate)
    if not MIN <= sample <= MAX:
        raise OverflowError
    return sample


def enumerate_labels(base, drop):
    """Count legal labels in one hour independently of the block formula."""
    for minute in range(61):
        for second in range(60):
            skip = drop if second == 0 and minute % 10 else 0
            for field in range(skip, base):
                yield minute, second, field
                if minute == 60:
                    return


def signed_label(index, base, drop):
    """Return sign, total minutes, seconds and frame using wide intermediates."""
    block, rest = divmod(abs(index), base * 600 - 9 * drop)
    skipped = 9 * block + max(0, rest - drop) // (60 * base - drop)
    seconds, field = divmod(abs(index) + drop * skipped, base)
    minute, second = divmod(seconds, 60)
    return index < 0, minute, second, field


def frame_number(negative, minute, second, field, base, drop):
    if minute < 0 or not 0 <= second < 60 or not 0 <= field < base:
        raise ValueError
    if minute % 10 and second == 0 and field < drop:
        raise ValueError
    magnitude = (minute * 60 + second) * base + field - drop * (minute - minute // 10)
    value = -magnitude if negative else magnitude
    if not MIN <= value <= MAX:
        raise OverflowError
    return value


class Boundaries(unittest.TestCase):
    def test_source_and_first_sample_differ(self):
        for frame, rate, source, first in (
            (-1, Fraction(24), -1_999, -2_000),
            (1, Fraction(24), 2_000, 2_000),
            (2, Fraction(30_000, 1_001), 3_203, 3_204),
        ):
            self.assertEqual(source_sample(frame, 48_000, rate), source)
            self.assertEqual(first_sample(frame, 48_000, rate), first)
        self.assertEqual(floor(3_203 * Fraction(30_000, 1_001) / 48_000), 1)

    def test_containment_for_signed_positions(self):
        for hz in SAMPLE_RATES:
            for rate in CADENCES:
                for sample in (MIN, MIN + 1, -hz, -1, 0, 1, hz, MAX - 1, MAX):
                    frame = floor(sample * rate / hz)
                    self.assertLessEqual(frame * hz / rate, sample)
                    self.assertLess(sample, (frame + 1) * hz / rate)
                    if ceil(frame * hz / rate) < MIN:
                        with self.assertRaises(OverflowError):
                            first_sample(frame, hz, rate)
                        continue
                    start = first_sample(frame, hz, rate)
                    self.assertEqual(floor(start * rate / hz), frame)
                    self.assertEqual(floor((start - 1) * rate / hz), frame - 1)
                for frame in (MIN, MAX):
                    with self.assertRaises(OverflowError):
                        first_sample(frame, hz, rate)
                    self.assertEqual(source_sample(frame, hz, rate), frame)

    def test_drop_boundaries(self):
        for base, drop, ten, hour in ((30, 2, 17_982, 107_892), (60, 4, 35_964, 215_784)):
            expected = {
                0: (0, 0, 0),
                base * 60 - 1: (0, 59, base - 1),
                base * 60: (1, 0, drop),
                ten - 1: (9, 59, base - 1),
                ten: (10, 0, 0),
                hour: (60, 0, 0),
            }
            for index, label in enumerate(enumerate_labels(base, drop)):
                self.assertEqual(signed_label(index, base, drop), (False, *label))
                self.assertEqual(frame_number(False, *label, base, drop), index)
                if index in expected:
                    self.assertEqual(label, expected.pop(index))
            self.assertFalse(expected)
            for field in range(drop):
                with self.assertRaises(ValueError):
                    frame_number(False, 1, 0, field, base, drop)
            for index in (MIN, -hour, -ten, -base * 60, -1, MAX):
                label = signed_label(index, base, drop)
                self.assertEqual(frame_number(*label, base, drop), index)
            with self.assertRaises(OverflowError):
                frame_number(*signed_label(MAX + 1, base, drop), base, drop)


if __name__ == "__main__":
    unittest.main()
