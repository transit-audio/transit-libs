"""Generate synthetic comparison inputs without running either estimator."""
import argparse
import csv
from fractions import Fraction as F
from hashlib import sha256
import io
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "crates/midi/clock/examples"))
from characterize import CHANGE, SEC, master, noise

SEED = 20270102
MS = 1_000_000
UNIT = 2_500_000_000


def cases():
    for bpm in (60, 120, 174, 300):
        yield f"steady-{bpm}", "steady", bpm, 0, 0
    for us in (500, 1000, 2000, 5000):
        yield f"gaussian-{us}us", "gaussian", 120, 0, us
    yield "millisecond", "floor", 120, 0, 0
    for a, b in [(120, v) for v in (60, 96, 114, 126, 144, 180)] + [(30, 300), (300, 30)]:
        yield f"step-{a}-{b}", "step", a, b, 0
    for b in (96, 144):
        yield f"step-120-{b}-1000us", "step", 120, b, 1000
    for slope in (-10, 10):
        yield f"ramp-120-to-{120+2*slope}", "ramp", 120, slope, 0
    for action in ("start", "continue"):
        for mode in ("continuous", "silent"):
            for delay in (375, 1000):
                yield f"{mode}-{action}-{delay}ms", mode, 125, (action, delay), 0
    yield "dropout", "dropout", 100, 0, 0
    for case in ("declared", "undeclared", "duplicate", "tied", "reopen-continuous", "reopen-reset", "gap-100ms"):
        yield case, case, 120, 0, 0
    yield "grid-180", "grid", 180, 0, 0


def text(lines):
    return ("\n".join(lines)+"\n").encode("ascii")


def build(mode, bpm, arg, us):
    quantum = {"grid": 2*MS, "floor": MS}.get(mode, 1)
    lines = [f"midi-capture 1 synthetic {quantum} 1", "midi-clock 1 1 12 1250000"]
    labels = []
    budget = ""
    ordinal = serial = last = 0
    jitter = noise("gaussian", SEED)

    def wire(kind, receipt, event, reference=None):
        nonlocal ordinal, serial, last
        ordinal += 1
        serial += kind == "clock"
        ref = "- -" if reference is None else f"{reference} 0"
        lines.append(f"{ordinal} {ref} {receipt} {event} {kind} {ordinal} {serial}")
        last = receipt

    wire("start", 0, 0)
    change = CHANGE+1
    pivot = F(CHANGE*UNIT, bpm)
    grid = [14]*18
    grid[3], grid[9], grid[14] = 12, 16, 12
    for i in range(775 if mode == "grid" else 768):
        k = i-CHANGE
        t = SEC + F(i*UNIT, bpm)
        if mode == "step" and k > 0:
            t = SEC + pivot + F(k*UNIT, arg)
            if k == 1:
                labels.append(f"{len(lines)+1} step {bpm*MS} {arg*MS} 12")
                budget = "Fixed reporting indices: half 3/6/12 (label 12), sustained 1% 12/24"
        if mode == "ramp" and k > 0:
            t = SEC + master(bpm, mode, arg, i)[0]
            if k == 1:
                labels.append(f"{len(lines)+1} ramp {arg*MS}")
                budget = "Two seconds at signed slope; peak ppm and lag only"
            if k == (2*bpm+2*arg)*2//5 + 1:
                labels.append(f"{len(lines)+1} end")
        if mode in ("silent", "continuous") and k > 0:
            action, delay = arg
            resume = int(SEC+pivot)+(delay+1)*MS
            if last < resume <= t:
                wire(action, resume, resume)
            if mode == "silent" and t < resume:
                continue
        if mode == "dropout" and k > 0:
            t += 24*F(UNIT,bpm)
            if k == 1:
                labels.append(f"{len(lines)+1} stall 2")
                budget = "25 periods since previous receipt: revealing Clock 1 plus one"
        if i == change and mode in ("declared", "undeclared"):
            serial += mode == "declared"
            continue
        if mode == "gap-100ms" and k > 0:
            t += 100*MS-F(UNIT,bpm)
        if mode.startswith("reopen-") and k > 0:
            if k == 1:
                lines.append(f"- - - {last+MS} - reopen 2")
                ordinal = serial = 0
                last = 0 if mode == "reopen-reset" else last+MS
                wire("start", last, last)
            if mode == "reopen-reset":
                t = F(k*UNIT,bpm)
        ref = round(t)
        event = receipt = ref
        if us:
            event = receipt = max(last, ref+round(next(jitter)*us*1000))
        if mode == "floor":
            event = int(t//MS)*MS
        if mode == "grid":
            cycles, rem = divmod(i,18)
            event = receipt = SEC+(cycles*250+sum(grid[:rem]))*MS
        if mode == "tied" and i == change:
            event = last
        wire("clock", receipt, event, ref)
        if i == CHANGE and mode == "duplicate":
            wire("clock", receipt, event)
        if i == CHANGE and mode in ("silent", "continuous"):
            wire("stop", receipt+MS, receipt+MS)
    return text(lines), labels, budget


def files():
    stream = io.StringIO()
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(["name","family","seed","sha256","truth_sha256","budget"])
    for name, mode, bpm, arg, us in cases():
        data, labels, budget = build(mode,bpm,arg,us)
        digest = sha256(data).hexdigest()
        yield f"fixtures/{name}.trace", data
        truth_digest = ""
        if labels:
            truth = text(["midi-truth 1 "+digest]+labels)
            truth_digest = sha256(truth).hexdigest()
            yield f"fixtures/{name}.truth", truth
        writer.writerow([name,mode,SEED if us else "",digest,truth_digest,budget])
    yield "manifest.csv", stream.getvalue().encode("ascii")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    expected = dict(files())
    for filename, data in expected.items():
        path = HERE / filename
        if args.write:
            path.parent.mkdir(exist_ok=True)
            path.write_bytes(data)
        elif path.read_bytes() != data:
            raise SystemExit(f"mismatch: {filename}")
    if set((HERE/"fixtures").iterdir()) != {HERE/f for f in expected if f.startswith("fixtures/")}:
        raise SystemExit("unexpected fixture set")
    print("S1 manifest SHA-256",sha256(expected["manifest.csv"]).hexdigest())
