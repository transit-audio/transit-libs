"""Compare synthetic arrivals to the integer estimator via the replay example."""
from itertools import permutations
from pathlib import Path
import random
import subprocess
import sys

from cadence_reference import Model, MAX, Q


def cases():
    for first in (249, 250):
        hit = first + 6
        yield 6, (3_000_000, 16384, 16384, 16384), [
            (1, i, 10_000_000 * (i + min(i, hit-1)))
            for i in [0, *range(first, hit+3)]]
    rng = random.Random(2731)
    for w in [2, 3, 4, 12, 18, 24]:
        for trigger in [None, (3_000_000, 16384, 16384, 16384)]:
            if w == 2 and trigger:
                continue
            for a, b in permutations([5, 30, 120, 180, 300, 1000], 2):
                origin = rng.choice([0, 2**54, MAX-40_000_000_000])
                stamps = [origin + round(2_500_000_000*(Q(min(i, 32), a)+Q(max(0, i-32), b)))
                          for i in range(65)]
                yield w, trigger, [(1, i, t) for i, t in enumerate(stamps)]
            trace = []
            t = i = 0
            for _ in range(3000):
                i += rng.choice([1]*30+[0, 2, 255, 256])
                t += rng.choice([rng.randrange(18_000_000, 23_000_000)]*20+
                                [0, -1, 1, 1_250_000, 500_000_000, 12_000_000_001])
                trace.append((2 if rng.randrange(100)==0 else 1, i, max(t, 0)))
            yield w, trigger, trace


def check(driver):
    messages, expected = [], []
    for w, trigger, trace in cases():
        model = Model(w, 1_250_000, trigger)
        messages.append((0, w, model.floor, int(bool(trigger)), *(trigger or [0]*4)))
        start = len(messages)-1
        for op, i, t in trace:
            if op == 2:
                model.cut()
            else:
                model.advance(i, t)
            deadline = min(MAX, t+int(model.basis*24))
            queries = [(op,t), (3,deadline), (3,min(MAX, deadline+1))]
            if model.last and t < model.last[1]:
                arrival = model.last[1]
                queries.extend([(3, arrival-1), (3, arrival), (3, min(MAX, arrival+1))])
            for cmd, now in queries:
                duration = [20_833_333_333, 1 << 40, 1][i%3]
                messages.append((cmd,i,t,now,duration))
                expected.append((start,len(messages)-1,(int(model.span_cancelled), *model.result(now,duration))))
    payload = ''.join(' '.join(map(str,m))+'\n' for m in messages)
    rows = subprocess.check_output([driver, "--events"], text=True, input=payload).splitlines()
    for (start, pos, want), row in zip(expected, rows, strict=True):
        got = tuple(map(int,row.split()))
        if got != want:
            print(messages[start], messages[max(start,pos-15):pos+1])
            raise AssertionError((pos, want, got))
    print(len(expected), "exact comparisons passed")


if __name__ == "__main__":
    check(Path(sys.argv[1]).resolve())
