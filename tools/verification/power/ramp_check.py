"""Check the recorded ramp endpoints, direction and conditional error budgets."""
import struct
import sys
from collections import defaultdict

from accuracy import D, ln2, nearest, number


def binary32(text):
    return number(struct.pack(">f", float(text)).hex())


def check(path):
    runs = defaultdict(list)
    with open(path, encoding="ascii") as source:
        for line in source:
            if line.startswith("11 "):
                _, tier, i, a, b, n, word = line.split()
                run = runs[int(tier), binary32(a), binary32(b), int(n)]
                assert int(i) == len(run)
                run.append(int(word, 16))
    assert len(runs) == 36
    reversals = []
    for (tier, a, b, n), words in runs.items():
        assert len(words) == n
        for x, got in [(a, words[0]), (b, words[-1])]:
            assert nearest((x * ln2).exp()) == got
        for i, (prev, got) in enumerate(zip(words, words[1:]), 1):
            assert 0 < got < 0x7f800000
            if (got - prev) * (b - a) < 0:
                reversals.append((tier, a, b, n, i, prev, got))
                print("reversal", tier, a, b, n, i, f"{prev:08x}", f"{got:08x}")
    # Pin the rejected study, never use these reversals as desired product behavior.
    assert sorted(reversals) == [
        (t, D(-1), binary32("-0.99999"), 64, 63, 0x3f00003e, 0x3f00003a)
        for t in (0, 1)
    ]


def limits():
    u = D(2) ** -24
    # Conditional on this relative bound for each prepared factor and anchor.
    eps = u + D("1e-11")
    for tier, rounding in enumerate([u, D(2) ** -53]):
        for tolerance in map(D, ["1e-6", "1e-5", "1e-4"]):
            for n in range(2, 4097):
                k = n - 2
                bound = (1 + eps)**(k + 1) * (1 + rounding)**k
                if tier:
                    bound *= 1 + u
                if bound - 1 > tolerance:
                    print("last length within bound", tier, tolerance, n - 1)
                    break
            else:
                raise AssertionError("search limit reached")


if __name__ == "__main__":
    check(sys.argv[1])
    limits()
