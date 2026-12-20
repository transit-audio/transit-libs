"""Compare constant-tempo binary64 scaling to exact positive half-sample ties.

Investigation only. This does not select a rounding policy or require Transit.
"""
from math import gcd


def compare(rate):
    ties = differences = 0
    first = None
    numerator = rate * 60
    for bpm in range(60, 181):
        denominator = bpm * 960
        period = denominator // gcd(numerator, denominator)
        # A reduced fraction can reach a half only for an even denominator.
        if period % 2:
            continue
        for tick in range(period // 2, 64 * 960 + 1, period):
            whole, remainder = divmod(tick * numerator, denominator)
            assert 2 * remainder == denominator
            ties += 1
            position = tick * (numerator / denominator)
            # Positive, ties away from zero. Python round uses ties to even.
            rounded = int(position) + (position - int(position) >= 0.5)
            if rounded != whole + 1:
                differences += 1
                if first is None:
                    first = bpm, tick, position, whole + 1
    return ties, differences, first


if __name__ == "__main__":
    for hz in (44_100, 48_000, 96_000):
        count, changed, example = compare(hz)
        print(f"{hz} Hz, {count} ties, {changed} differences, first (BPM, tick, float, exact rounded) {example}")
