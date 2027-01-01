"""Compare the binary64-factor recurrence with real log-linear placement."""
from collections import defaultdict
import sys

from accuracy import D, ln2, nearest, number
from ramp_check import binary32


def check(path):
    groups = defaultdict(list)
    with open(path, encoding="ascii") as stream:
        for line in stream:
            if line.startswith("ratio "):
                _, n, a, b, i, word = line.split()
                values = groups[int(n), binary32(a), binary32(b)]
                assert int(i) == len(values)
                values.append(number(word))
    assert len(groups) == 18
    for size in (16, 64, 512):
        worst = D(0)
        backward = 0
        for (n, a, b), values in groups.items():
            if n != size:
                continue
            assert len(values) == n
            for i, value in enumerate(values):
                ref = ((a + (b-a)*i/(n-1))*ln2).exp()
                worst = max(worst, abs(value/ref-1))
                if i in (0, n-1):
                    assert nearest(ref) == nearest(value)
                if i and (value-values[i-1])*(b-a) < 0:
                    backward += 1
        print(size, f"{worst:.6e}", backward)


if __name__ == "__main__":
    check(sys.argv[1])
