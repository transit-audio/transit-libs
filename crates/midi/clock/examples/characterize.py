"""Generate the clock study and drive the public replay example. Standard library only."""
import argparse
import csv
import io
import subprocess
from collections import Counter
from decimal import Decimal as D, getcontext
from fractions import Fraction
from pathlib import Path
from random import Random

getcontext().prec = 48
SEC = 1_000_000_000
UNIT = D(60 * SEC) / 24  # exact period numerator, in BPM ns
CHANGE = 96
PROFILES = {"line": "", "trigger": " 3000000 16384 16384 16384"}
OUTPUT = Path(__file__).with_name("clock-results.csv")


def cases():
    for rate in (30, 60, 120, 174, 300):
        yield rate, "steady", 0
        for mode in ("floor-ms", "round-ms"):
            yield rate, mode, 0
            yield rate, mode, 10
        for size in (2, 4, 8):
            yield rate, "batch", size
        for mode in ("uniform", "gaussian"):
            for us in (100, 500, 1000, 2000, 5000):
                yield rate, mode, us
                yield rate, "delivery-" + mode, us
        for ms in (1, 3, 10):
            yield rate, "burst", ms
            yield rate, "stamped", ms
    for pct in (-20, -5, -1, 1, 5, 20):
        yield 120, "step", pct
    for slope in (-10, -1, 1, 10):
        yield 120, "ramp", slope
    for mode in ("missing", "repeated", "stop", "stopped-clocks"):
        yield 120, mode, 0
    for ns in (-1, 0, 1):
        yield 100, "stall", ns
        yield 100, "known-gap", ns


def noise(mode, seed=20270102):
    rng = Random(seed)
    scale = D(1 << 52)

    def uniform():
        return (D(rng.getrandbits(53)) + D("0.5")) / scale - 1

    while True:
        if mode == "uniform":
            yield uniform()
        else:
            x, y = uniform(), uniform()
            radius = x*x + y*y
            if 0 < radius < 1:
                factor = (-2 * radius.ln() / radius).sqrt()
                yield x * factor
                yield y * factor


def master(rate, mode, amount, index):
    """Return ideal time and instantaneous BPM independently of the follower."""
    p = UNIT / rate
    if index <= CHANGE:
        return index*p, D(rate)
    k = index - CHANGE
    base = CHANGE*p
    if mode == "step":
        bpm = D(rate) * (100 + amount) / 100
        return base + k*UNIT/bpm, bpm
    if mode == "ramp":
        duration = 10 if abs(amount) == 1 else 2
        final = rate + duration * amount
        pulses = (final + rate) * duration // 5
        if k <= pulses:
            bpm = D(rate*rate + 5*amount*k).sqrt()
            return base + 5*k*SEC/(bpm + rate), bpm
        return base + duration*SEC + (k-pulses)*UNIT/final, D(final)
    if mode in ("stall", "known-gap"):
        return index*p + 23*p + amount, D(rate)
    if mode == "stop":
        return index*p + SEC, D(rate)
    return index*p, D(rate)


def generate(profile, rate, mode, amount):
    lines = ["midi-clock 1 1 12 1250000" + PROFILES[profile]]
    pulses = {}
    jitter = noise(mode.removeprefix("delivery-"))
    previous = 0
    origin = SEC
    lines.append("0 - start 1 0")
    for i in range(768):
        if mode == "missing" and i == CHANGE + 1:
            continue
        if mode == "repeated" and i > CHANGE and (i-CHANGE) % 8 == 1:
            continue
        time, bpm = master(rate, mode, amount, i)
        stamp = time + origin
        if mode.removeprefix("delivery-") in ("gaussian", "uniform"):
            stamp += next(jitter) * amount * 1000
        if mode == "batch":
            last = (i // amount + 1) * amount - 1
            stamp = last * UNIT / rate + origin
        # Quantize the rational grid directly. A rounded decimal can cross an exact boundary.
        exact = Fraction(i * 2_500_000_000, rate) + origin
        if mode in ("burst", "stamped") or (mode.endswith("-ms") and amount):
            quantum = amount * 1_000_000
            stamp = -(-exact // quantum) * quantum
        now = max(previous, round(stamp))
        serial = i + 1 + (23 if mode == "known-gap" and i > CHANGE else 0)
        sample = round(time + origin) if mode == "stamped" else now
        if mode.startswith("delivery-"):
            now = max(previous + 1, now)
            sample = "-"
        elif mode.endswith("-ms"):
            ideal_ms = exact / 1_000_000
            sample = (ideal_ms.numerator // ideal_ms.denominator if mode == "floor-ms" else round(ideal_ms)) * 1_000_000
        lines.append(f"{now} {sample} clock {len(lines)} {serial}")
        pulses[len(lines) - 1] = (i, time + origin, bpm, now)
        previous = now
        if i == CHANGE and mode in ("stop", "stopped-clocks"):
            lines.append(f"{now} - stop {len(lines)} {i+1}")
            if mode == "stop":
                lines.append(f"{now+SEC} - continue {len(lines)} {i+1}")
        if i == CHANGE + 48 and mode == "stopped-clocks":
            lines.append(f"{now} - continue {len(lines)} {i+1}")
        if i == CHANGE and mode in ("stall", "known-gap"):
            lines.append(f"{now + 600_000_000 + amount} - poll")
    return lines, pulses


def run(exe, lines):
    raw = "\n".join(lines) + "\n"
    result = subprocess.run([str(exe)], input=raw.encode(), stdout=subprocess.PIPE, check=True)
    for i, (line, row) in enumerate(zip(lines, result.stdout.decode("ascii").splitlines(), strict=True)):
        original, report = row.split(" | ")
        if original != line:
            raise ValueError(f"trace mismatch at line {i+1}")
        yield i, dict(field.split("=") for field in report.split())


def fmt(value):
    return "-" if value is None else f"{value:.3f}"


def worst(values):
    return max(map(abs, values), default=None)


def characterize(exe, profile, rate, mode, amount):
    lines, pulses = generate(profile, rate, mode, amount)
    facts = Counter()
    delivery = []
    errors, phase, predictions, beat, overshoot, lag = [], [], [], [], [], []
    valid = {}
    prev = None
    withdrawn = restored = longest = unavailable = streak = 0
    first = None
    seen = 0
    last = 0
    releases = []
    pause_at = None
    t0 = pulses[2][3]
    pivot = pulses[2][1] + CHANGE * UNIT / rate
    # All-pairs slope check for the uninterrupted, detector-off cases.
    check_fit = profile == "line" and mode in (
        "steady", "step", "ramp", "missing", "repeated", "stamped", "floor-ms", "round-ms"
    )
    points = []
    for line, data in run(exe, lines):
        if not line:
            continue
        action = data["action"].split(",")
        facts[action[0]] += 1
        if data["stall"] != "-":
            facts["stall"] += 1
        if data["retired"] != "-":
            facts["retired"] += 1
        if action[0] == "advanced" and action[-1] == "true":
            facts["resumed"] += 1
        facts["omitted"] += int(data["gap"])
        current = data["choice"].startswith("current,")
        if prev is not None and prev != current:
            if current:
                restored += 1
                releases.append((pause_at, int(data["at"])))
            else:
                withdrawn += 1
                pause_at = int(data["at"])
        if first is not None:
            prev = current
        if line not in pulses:
            continue
        i, truth, bpm, now = pulses[line]
        delivery.append(now - truth)
        last = now
        seen += 1
        for label in ("tied", "rollback", "short", "truncated"):
            if data[label] == "true":
                facts[label] += 1
        if check_fit:
            fields = lines[line].split()
            points.append((int(fields[4]), int(fields[1])))
            points = points[-13:]
            if current != (len(points) > 1):
                raise ValueError(f"unexpected availability at {i}")
        if not current:
            unavailable += 1
            streak += 1
            longest = max(streak, longest)
            continue
        streak = 0
        if first is None:
            first = (seen, now-t0)
            prev = True
        _, p, q = data["choice"].split(",")
        if check_fit:
            numerator, denominator = 0, 0
            for j, (x, y) in enumerate(points):
                for u, v in points[:j]:
                    numerator += (x-u) * (y-v)
                    denominator += (x-u)**2
            if numerator * int(q) != denominator * int(p):
                raise ValueError(f"period disagrees with all-pairs slope at {i}")
        period = D(p) / D(q)
        estimated = UNIT/period
        error = (period*bpm/UNIT - 1)*1_000_000
        valid[i] = (estimated, error, truth, period)
        if i >= 640:
            errors.append(error)
        serial, stamp = map(int, data["phase"].split(","))
        if serial != int(lines[line].split()[4]):
            raise ValueError("wrong phase serial")
        phase.append(stamp - truth)
        following = master(rate, mode, amount, i+1)[0] + SEC
        if not (i == CHANGE and mode in ("stall", "known-gap", "stop")):
            predictions.append(stamp + period - following)
        if i >= 24 and all(k in valid for k in range(i-24, i+1)):
            if mode not in ("stop", "stall", "known-gap") or not i-24 <= CHANGE < i:
                beat.append(sum(valid[k][3] for k in range(i-24, i)) - (truth-valid[i-24][2]))
        if mode in ("ramp","step") and i > CHANGE:
            overshoot.append(max(D(0), (estimated-bpm) * (1 if amount > 0 else -1)))
            if mode == "ramp" and bpm != master(rate, mode, amount, 767)[1]:
                lag.append((bpm-estimated) * 1000 / amount)

    half = settle = None
    if mode in ("step", "ramp"):
        final = master(rate, mode, amount, 767)[1]
        end = pivot if mode == "step" else pivot + (10 if abs(amount)==1 else 2)*SEC
        for i, (est, _, truth, _) in valid.items():
            if truth <= pivot:
                continue
            if half is None and (est-rate)/(final-rate) >= D("0.5"):
                half = (truth-pivot)/1_000_000
            if settle is None and truth > end and all(j in valid and abs(valid[j][0]/final-1) <= D("0.01") for j in range(i, i+4)):
                settle = (truth-end)/1_000_000
    if prev is False:
        releases.append((pause_at, None))
    return {
        "profile": profile, "bpm": rate, "case": mode, "amount": amount,
        "first_clock": first[0] if first else "-", "first_ns": first[1] if first else "-",
        "clocks": seen, "unavailable": unavailable, "longest_invalid": longest,
        "withdrawals": withdrawn, "restorations": restored,
        "worst_hold_ns": max(((b if b is not None else last)-a for a, b in releases), default=0),
        "first_out_ns": releases[0][0]-t0 if releases else "-",
        "first_back_ns": releases[0][1]-t0 if releases and releases[0][1] is not None else "-",
        "settled_n": len(errors), "max_ppm": fmt(worst(errors)),
        "rms_ppm": fmt((sum(x*x for x in errors)/len(errors)).sqrt() if errors else None),
        "min_bpm": fmt(min((x[0] for x in valid.values()), default=None)),
        "max_bpm": fmt(max((x[0] for x in valid.values()), default=None)),
        "delivery_ns": fmt(worst(delivery)), "position_ns": fmt(worst(phase)), "next_ns": fmt(worst(predictions)), "beat_ns": fmt(worst(beat)),
        "half_ms": fmt(half), "settle_ms": fmt(settle), "ramp_lag_ms": fmt(worst(lag)),
        "overshoot_bpm": fmt(max(overshoot, default=None)),
        "facts": " ".join(f"{key}={n}" for key, n in sorted(facts.items()) if n),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, help="path to the source_trace executable")
    parser.add_argument("--write", action="store_true", help="replace the evidence CSV")
    parser.add_argument("--trace", metavar="PROFILE:BPM:CASE:AMOUNT", help="emit one trace on stdout")
    args = parser.parse_args()
    inputs = [(profile, *case) for profile in PROFILES for case in cases()]
    if args.trace:
        if args.write:
            parser.error("use either --trace or --write")
        for case in inputs:
            if ":".join(map(str, case)) == args.trace:
                print("\n".join(generate(*case)[0]))
                return
        parser.error("unknown case")
    if not args.exe:
        parser.error("supply --exe or --trace")
    out = io.StringIO()
    rows = [characterize(args.exe.resolve(), *case) for case in inputs]
    writer = csv.DictWriter(out, fieldnames=rows[0].keys(), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    if args.write:
        OUTPUT.write_bytes(out.getvalue().encode())
    elif OUTPUT.read_text(encoding="ascii") != out.getvalue():
        raise SystemExit("clock-results.csv differs")
    print(f"{len(rows)} cases, {sum(r['clocks'] for r in rows)} delivered Clocks")


if __name__ == "__main__":
    main()
