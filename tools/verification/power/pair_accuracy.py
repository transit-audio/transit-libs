"""Score the two independent conversions, with the application floor included."""
from collections import defaultdict
import sys

from accuracy import D, ln10, nearest, number


def check(path):
    rows = defaultdict(list)
    floor = D(-144)
    with open(path, encoding="ascii") as stream:
        for line in stream:
            group, tier, idx, a, b, level, gain = line.split()
            x, db, l, g = map(number, (a, b, level, gain))
            target = max(floor, 20*x.ln()/ln10) if x else floor
            assert l.is_finite() and l >= floor and g.is_finite()
            assert (db <= floor) == (gain == "00000000")
            if x <= D("6e-8"):
                assert l == floor
            gain_error = abs(20*g.ln()/ln10-min(db, 200)) if g else D(0)
            expected_floor = nearest(target) == nearest(floor)
            rows[group, tier].append((int(idx), x, db, l, g, abs(l-target),
                                      gain_error, (l == floor) != expected_floor))
    assert len(rows) == 12
    print("set tier level_max_dB gain_max_dB floor_disagreements level_back gain_back")
    for key, r in sorted(rows.items()):
        assert [v[0] for v in r] == list(range(512))
        def back(column):
            ordered = sorted(r, key=lambda v: v[column])
            return sum(a[column+2] > b[column+2] for a,b in zip(ordered,ordered[1:]))
        print(*key, f"{float(max(v[5] for v in r)):.6g}",
              f"{float(max(v[6] for v in r)):.6g}", sum(v[7] for v in r),
              back(1), back(2))


if __name__ == "__main__":
    check(sys.argv[1])
