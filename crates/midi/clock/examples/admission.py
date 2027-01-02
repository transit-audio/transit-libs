"""Compare admission experiments offline without adding any library entry point."""
import argparse
import csv
import io
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from characterize import D, SEC, UNIT, master
from followup import HERE, draws, save


def build(directory):
    # Extend a scratch copy only. No substitutions inside the implementation.
    src = directory / "src"
    shutil.copytree(HERE.parent / "src", src)
    shutil.copyfile(HERE.parent / "README.md", directory / "README.md")
    shutil.copyfile(HERE / "study/grid.rs", src / "grid.rs")
    with (src / "source.rs").open("ab") as out:
        for name in ("trial", "score"):
            out.write(b"\n" + (HERE / f"study/{name}.rs").read_bytes())
    with (src / "lib.rs").open("ab") as out:
        out.write(b"\nextern crate std; mod grid; fn main() { source::study() }\n")
    exe = directory / ("trial.exe" if os.name == "nt" else "trial")
    subprocess.run(["rustc", "--edition=2024", "-O", "-Dwarnings", "-C", "overflow-checks=yes",
                    src / "lib.rs", "-o", exe], check=True)
    return exe


def control(mode, value, bpm=120):
    step = value if mode in ("step", "step-tie", "step-early") else 0
    slope = value if mode == "ramp" else 0
    items = [f"{mode},{bpm},{value}", step, slope]
    previous = 0
    for j in range(768):
        slot = j
        if mode in ("known", "hidden", "loss") and j >= 97:
            slot += value
        if mode == "extra" and j >= 97:
            slot -= 1
        serial = (slot if mode == "known" else j) + 1
        shape = "step" if step else mode
        t, rate = master(bpm, shape, value, slot)
        ideal = round(SEC + t)
        stamp = ideal
        if mode == "tie" and (j == 96 or (value and j > 96 and (j-96) % value == 0)):
            stamp = round(SEC + master(bpm, shape, value, slot+1)[0])
        if mode == "step-tie" and j == 96:
            stamp = round(SEC + master(bpm, shape, value, 97)[0])
        if mode in ("step-early", "tie-early") and j == 97:
            stamp = previous
        if mode == "extra" and j == 97:
            stamp += value
        if mode == "rollback" and j == 97:
            stamp = previous - 1
        if mode == "startup" and j == 1:
            stamp = previous
        if mode == "batch":
            stamp = round(SEC + UNIT * (j + value-1-j % value)/bpm)
        if mode == "late" and j == 97:
            previous = stamp + value * 1_000_000
        previous = max(previous, stamp)
        items.extend([serial, stamp, previous, int(mode == "loss" and j == 97),
                      ideal, round(rate * D(1_000_000)), slot])
    return " ".join(map(str, items))


def controls():
    for bpm in (30, 60, 100, 120, 174, 300):
        for mode, values in (("steady", (0,)), ("tie", (0, 6, 24, 96)),
                             ("batch", (2, 4, 8)), ("extra", (0, 1, 1_249_999)),
                             ("tie-early", (0,)), ("startup", (0,)), ("rollback", (0,)),
                             ("late", (100, 300, 510, 1000))):
            for value in values:
                yield control(mode, value, bpm)
        for mode in ("known", "hidden", "loss"):
            for value in (1, 2, 3, 23):
                yield control(mode, value, bpm)
    for mode in ("step", "step-tie", "step-early"):
        for value in (-20, -5, -1, 1, 5, 20, 100):
            yield control(mode, value)
    for slope in (-10, -1, 1, 10):
        yield control("ramp", slope)
    for delta in (-1, 0, 1):
        yield control("stall", delta, 100)


def compare(cmd, payload, population):
    output = subprocess.run(cmd, input=payload, stdout=subprocess.PIPE, check=True)
    rows = list(csv.DictReader(io.StringIO(output.stdout.decode("ascii"))))
    for row in rows:
        assert None not in row and None not in row.values()
        n = int(row["n"])
        valid = n - int(row["missing"])
        row.update(population=population, unavailable_pct=round(100*(n-valid)/n, 6),
                   bad_pct=round(100*int(row["bad1"])/n, 6),
                   conditional_pct=round(100*int(row["bad1"])/valid, 6) if valid else "-")
        if row["variant"] == "base":
            base = row
        assert all(row[key] == base[key] for key in ("profile", "case", "amount", "bpm", "count_delta"))
        if row["case"] in ("startup", "batch", "rollback") and row["variant"] != "third":
            assert row["exceptions"] == "0"
        if row["case"] == "batch":
            assert row["degraded"] == "1" and valid == 0
        row["delta_bad"] = int(row["bad1"]) - int(base["bad1"])
        row["delta_missing"] = int(row["missing"]) - int(base["missing"])
    return rows


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--controls-only", action="store_true")
    parser.add_argument("--development-only", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder:
        exe = build(Path(folder))
        tests = list(controls())
        rows = compare([exe], "\n".join(tests).encode("ascii"), "controls")
        assert len(rows) == len(tests)*7
        save("admission-controls", rows, args.write)
        if args.controls_only:
            return
        with (HERE / "jitter-results.csv").open(encoding="ascii") as data:
            frozen = {(r["case"], r["bpm"], r["us"], r["profile"]): r for r in csv.DictReader(data)}
        for seed, name in ((0, "development"), (10000, "reserved")):
            rows = compare([exe, "bulk"], b"".join(draws(seed)), name)
            assert len(rows) == 700
            if seed == 0:
                for r in rows:
                    if r["variant"] == "base":
                        old = frozen[r["case"], r["bpm"], r["amount"], r["profile"]]
                        assert round(float(old["mean"])*500) == int(r["missing"])
                        assert old["worst_run"] == r["longest"]
            save("admission-" + name, rows, args.write)
            if args.development_only:
                break


if __name__ == "__main__":
    main()
