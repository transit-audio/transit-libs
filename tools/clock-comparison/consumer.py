"""Compare the public consumer to the capture scorer's replay on trusted S1 files."""
import argparse
from collections import Counter
from pathlib import Path
import subprocess

from compare import capture, cases


def expected(report):
    words = report["words"].split(",")
    choice = report["choice"].split(",")
    token = support = "-"
    if choice[0] != "-":
        token = f"{choice[1]}/{choice[2]}"
        if choice[0] == "held":
            token += "@"+choice[3]
        elif choice[0] == "current":
            # ADR 0027 status fields, independently of the support query.
            status = int(words[11])
            window = status & 31
            intervals = (status >> 5) & 31
            span = (status >> 10) & 255
            support = f"{intervals}/{window}/{int(span > intervals)}"
        else:
            raise ValueError(f"unknown period choice {choice}")
    return words+[token, support]


def check(exe, consumer, name, data):
    _, gen, items, shift = capture.parse(data, exe)
    stats = Counter()
    for profile, options in capture.PROFILES.items():
        for receipt in (False, True):
            lines = [f"{gen} {int(bool(options))}"]
            for item in items:
                fields = item.fields.copy()
                if item.kind != "clock" or receipt:
                    fields[1] = "-"
                lines.append(" ".join(fields))
            result = subprocess.run([consumer], input=("\n".join(lines)+"\n").encode("ascii"),
                                    capture_output=True)
            label = f"{name} {profile} receipt={receipt}"
            if result.returncode:
                raise ValueError(f"{label}: {result.stderr.decode(errors='replace')}")
            reports = capture.replay(exe, f"midi-clock 1 {gen} 12 1250000"+options,
                                     items, shift, receipt)
            actual = result.stdout.decode("ascii").splitlines()
            if len(actual) != len(items):
                raise ValueError(f"{label}: {len(actual)} outputs for {len(items)} inputs")
            clocks = 0
            for item, report, line in zip(items, reports, actual, strict=True):
                clocks += item.kind == "clock"
                wanted = [str(int(clocks >= 48))] + expected(report)
                if line.split() != wanted:
                    raise ValueError(f"{label} line {item.line}: expected {wanted}, got {line}")
                stats[report["choice"].split(",")[0]] += 1
                stats["bridged"] += wanted[-1].endswith("/1")
    return stats


# S1 has declared gaps and silent stops but no explicit loss records.
LOSS = b"""midi-clock 1 7 12 1250000
0 - start 1 0
1000000 0 clock 2 1
21000000 20000000 clock 3 2
22000000 - loss 4 pulses
61000000 60000000 clock 5 4
81000000 80000000 clock 6 5
85000000 - poll
90000000 - cut 7 transport 81000000
91000000 - stop 8 5
92000000 - continue 9 5
101000000 100000000 clock 10 6
800000000 - poll
810000000 - reopen 8
0 - start 1 0
0 0 clock 2 1
20000000 20000000 clock 3 2
"""


# Omitted Clocks make the reported control boundary differ from the last
# delivered serial. A missing mark would change the resulting count or fit.
MARKS = b"""midi-clock 1 7 12 1250000
0 - clock 1 1
21000000 - start 2 2
40000000 - clock 3 3
60000000 - clock 4 4
81000000 - stop 5 5
101000000 - continue 6 6
120000000 - clock 7 7
140000000 - clock 8 8
161000000 - stop 9 9
162000000 - start 10 9
180000000 - clock 11 10
"""


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scorer", type=Path)
    parser.add_argument("consumer", type=Path)
    args = parser.parse_args()
    pair = args.scorer.resolve(), args.consumer.resolve()
    counts = Counter()
    for name, _, data, _ in cases(None):
        counts.update(check(*pair, name, data))
    print("S1:", dict(counts))
    print("Separate loss and reopen control:", dict(check(*pair, "loss", LOSS)))
    print("Separate watermark control:", dict(check(*pair, "marks", MARKS)))
