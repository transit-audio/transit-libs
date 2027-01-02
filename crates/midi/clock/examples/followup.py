"""Generate clock evidence using only the standard library and the two Rust examples."""
import argparse
import csv
import io
import struct
import subprocess
from fractions import Fraction as F
from itertools import islice
from pathlib import Path

from characterize import PROFILES, noise, run

HERE = Path(__file__).resolve().parent
TICKS = (2, 3, 5, 12, 24, 48)
RATES = (30, 60, 100, 120, 174, 300)
MS = 1_000_000
UNIT = 2_500_000_000


def save(name, rows, write):
    data = io.StringIO()
    writer = csv.DictWriter(data, fieldnames=rows[0].keys(), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    path = HERE / (name + ".csv")
    if write:
        path.write_bytes(data.getvalue().encode())
    elif path.read_text(encoding="ascii") != data.getvalue():
        raise ValueError(f"{path} differs")
    print(name, len(rows))


def draws(start):
    for mode in ("uniform", "gaussian"):
        for seed in range(start, start + 500):
            yield struct.pack("<768q", *(round(x * 10**9) for x in islice(noise(mode, seed), 768)))


def pct(seq, n):
    return sorted(seq)[(n * len(seq) - 1) // 100]


def jitter(exe, write):
    raw = subprocess.run([exe], input=b"".join(draws(0)), stdout=subprocess.PIPE, check=True)
    groups = {}
    for row in csv.reader(io.StringIO(raw.stdout.decode("ascii"))):
        data = groups.setdefault(tuple(row[:4]), [])
        assert int(row[4]) == len(data)
        data.append([int(x) if x != "-" else None for x in row[5:]])
    assert len(groups) == 200
    results = []
    for keys, rows in groups.items():
        assert len(rows) == 500
        out = dict(zip(("profile", "bpm", "case", "us"), keys, strict=True))
        lost, longest, above, first, *errors = zip(*rows, strict=True)
        out.update(mean=sum(lost)/500, worst=max(lost), worst_run=max(longest),
                   never=first.count(0), startup_only=lost.count(1), bad_period=sum(above))
        for n in (5, 25, 50, 75, 95, 99):
            out[f"p{n}"] = pct(lost, n)
        for n, col in zip(TICKS, errors, strict=True):
            good = [x for x in col if x is not None]
            out[f"valid{n}"] = len(good)
            out[f"p95_ppb{n}"] = pct(good, 95) if good else "-"
            out[f"max_ppb{n}"] = max(good, default="-")
        results.append(out)
    save("jitter-results", results, write)


def properties(exe, profile, rate, case, amount, rule="split", offset=0, length=192):
    lines = ["midi-clock 1 1 12 1250000" + PROFILES[profile], "0 - start 1 0"]
    previous = 0
    change = 48
    gaps = amount if case in ("known", "hidden") else 0
    for i in range(length):
        grid = i + (gaps if i >= change else 0)
        t = F(grid * UNIT, rate) + 1_000_000_000 + offset
        event = delivery = round(t)
        if case in ("floor", "nearest"):
            event = (int(t / MS) if case == "floor" else round(t / MS)) * MS
            if amount:
                delivery = -(-t // (amount * MS)) * amount * MS
        elif case == "tie":
            if i >= change and (i == change or (amount and (i-change) % amount == 0)):
                delivery = event = round(t + F(UNIT, rate))
        elif case == "late" and i == change:
            delivery += amount * MS
        elif case == "batch":
            event = delivery = round(t + F((amount-1-i % amount)*UNIT, rate))
        elif case in ("callback", "accurate"):
            delivery = -(-t // (amount * MS)) * amount * MS
            if case == "callback":
                event = delivery
        delivery = max(delivery, previous)
        previous = delivery
        if rule == "event":
            delivery = event
        elif rule == "delivery":
            event = delivery
        elif rule == "midpoint":
            event = (event + delivery) // 2
        elif rule == "project":
            # Use delivery only inside the known quantizer cell.
            lo = event - (MS // 2 if case == "nearest" else 0)
            event = max(lo, min(delivery, lo + MS - int(case == "floor")))
        serial = (grid if case == "known" else i) + 1
        lines.append(f"{delivery} {event} clock {i+2} {serial}")
    reads, positions, after = [], [], []
    stalls = resumed = 0
    for n, result in run(exe, lines):
        if n < 2:
            continue
        i = n-2
        stalls += int(result["stall"] != "-")
        resumed += int(result["action"].endswith(",true"))
        choice = result["choice"].split(",")
        period = F(int(choice[1]), int(choice[2])) if choice[0] == "current" else None
        reads.append(period)
        if period is not None:
            stamp = int(result["phase"].split(",")[1])
            positions.append(stamp - F((i + (gaps if i >= change else 0))*UNIT, rate) - 1_000_000_000 - offset)
        if i >= change:
            after.append(period)
    # Advanced count fields after the action name end with offset, total, resumed.
    count = int(result["action"].split(",")[-2])
    behind = length + gaps - count
    assert behind == (gaps if case == "hidden" else 0)
    errors = [abs(p*rate / UNIT - 1)*1_000_000 if p else None for p in reads]
    bad = [p for p in after if p and abs(UNIT/p - rate)*100 > rate]
    recovery = next((j for j in range(len(after)-3) if all(
        p and abs(UNIT/p-rate)*100 <= rate for p in after[j:j+4])), None)
    tail = [float(e) for e in errors[-64:] if e is not None]
    return dict(
        profile=profile, bpm=rate, case=case, amount=amount, rule=rule,
        first=next((j+1 for j,p in enumerate(reads) if p), "-"),
        missing=reads.count(None), bad=len(bad),
        bad_ms=round(len(bad)*UNIT/rate/MS, 4),
        recovery_clocks="-" if recovery is None else recovery,
        min_bpm=round(float(min((UNIT/p for p in reads if p), default=0)), 5) if positions else "-",
        behind=behind, behind_ns=round(behind*UNIT/rate, 3),
        stalls=stalls, resumes=resumed, current_tail=len(tail),
        rms_ppm=round((sum(e*e for e in tail)/len(tail))**0.5, 3) if tail else "-",
        phase_ns=round(float(max(map(abs,positions))), 3) if positions else "-",
        **{f"ppm{j}":round(float(errors[j-1]),3) if reads[j-1] else "-" for j in TICKS},
    )


def families():
    for case in ("steady", "tie"):
        for amount in ((0,) if case == "steady" else (0, 6, 24, 96)):
            yield case, amount, "split"
    for case in ("hidden", "known"):
        for amount in (1, 2, 3, 23):
            yield case, amount, "split"
    for ms in (100, 300, 510, 1000):
        for rule in ("event", "delivery", "split", "midpoint"):
            yield "late", ms, rule
    for amount in (2, 4, 8):
        yield "batch", amount, "split"
    for case in ("callback", "accurate"):
        for ms in (1, 3, 10):
            yield case, ms, "split"
    for case in ("floor", "nearest"):
        for ms in (0, 1, 3, 10):
            for rule in ("event", "delivery", "split", "midpoint", "project"):
                yield case, ms, rule


def alignment(exe):
    for bpm in RATES:
        for mode in ("floor", "nearest"):
            rows = [properties(exe, "line", bpm, mode, 0, offset=round(MS*j/97), length=96)
                    for j in range(97)]
            yield dict(bpm=bpm, case=mode,
                       max_ns=max(r["phase_ns"] for r in rows),
                       rms_min=min(r["rms_ppm"] for r in rows),
                       rms_max=max(r["rms_ppm"] for r in rows),
                       **{f"max_ppm{i}":max(r[f"ppm{i}"] for r in rows) for i in TICKS})


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path, help="Cargo release/examples directory")
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    directory = args.directory.resolve()
    exe = directory / "source_trace"
    jitter(directory / "jitter", args.write)
    save("stamp-results", [properties(exe, profile, bpm, *case)
                           for profile in PROFILES for bpm in RATES for case in families()], args.write)
    save("alignment-results", list(alignment(exe)), args.write)


if __name__ == "__main__":
    main()
