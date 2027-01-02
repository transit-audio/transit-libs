"""Score a complete frozen set, or a caller-owned directory of private traces."""
import argparse
import csv
import io
import json
from hashlib import sha256
from pathlib import Path
import sys
import subprocess
from fractions import Fraction

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "crates/midi/clock/examples"))
import capture

FROZEN = "443957629cdf9da9db2ae45db4d89ce6e0a0da440ee42063385729a5d4b19f95"

# Scoring supplement to the immutable input manifest (one-based Clock, BPM).
with (HERE/"reference-manifest.csv").open(encoding="ascii") as file:
    DISTURBANCES = {row["family"]: (int(row["clock"]), int(row["bpm"]))
                    for row in csv.DictReader(file)}


def cases(private):
    if private is not None:
        traces = sorted(private.glob("*.trace"))
        if not traces:
            raise ValueError("no private traces")
        for path in traces:
            if not path.stem[0].isalnum():
                raise ValueError("private trace name must begin with a letter or digit")
            yield path.stem, "private", path.read_bytes(), None
        return
    manifest = (HERE / "manifest.csv").read_bytes()
    if sha256(manifest).hexdigest() != FROZEN:
        raise ValueError("S1 manifest digest mismatch")
    for row in csv.DictReader(manifest.decode("ascii").splitlines()):
        name = row["name"]
        path = HERE / "fixtures" / name
        data = path.with_suffix(".trace").read_bytes()
        truth = path.with_suffix(".truth").read_bytes() if row["truth_sha256"] else None
        if sha256(data).hexdigest() != row["sha256"] or (
                truth is not None and sha256(truth).hexdigest() != row["truth_sha256"]):
            raise ValueError(f"{name}: fixture digest mismatch")
        yield name, row["family"], data, truth


def budgets(seq, old, new):
    """One-based, including the first changed Clock. Missing breaks settlement."""
    unit = capture.paired.MICRO
    direction = 1 if new > old else -1
    half = next((i for i, p in enumerate(seq, 1) if p is not None
                 and direction*(2*unit-(old+new)*p) >= 0), None)
    settled = None
    for i in range(len(seq), 0, -1):
        p = seq[i-1]
        if p is None or 100*abs(unit-new*p) > new*p:
            break
        settled = i
    result = {}
    for key, hit, limits in (("half", half, (3, 6, 12)), ("settled", settled, (12, 24))):
        result[key] = hit
        result[key+"_available"] = hit is not None
        for n in limits:
            result[f"{key}_by_{n}"] = hit is not None and hit <= n
            result[f"available_at_{n}"] = len(seq) >= n and seq[n-1] is not None
    result["available_at_end"] = bool(seq and seq[-1] is not None)
    return result


def exact_sequences(data, external, exe):
    # Steps and planted disturbances each have one epoch. Replay to retain
    # rational periods rather than deriving boundary decisions from JSON floats.
    _, gen, items, shift = capture.parse(data, exe)
    keys = ((gen.encode(), r.fields[4].encode()) for r in items if r.kind == "clock")
    readings = capture.paired.readings(external, keys, sha256(data).hexdigest())
    sequences = {"external": [p for p, _ in readings]}
    for name, options in capture.PROFILES.items():
        for receipt in (False, True):
            header = f"midi-clock 1 {gen} 12 1250000"+options
            periods = []
            capture.series(items, capture.replay(exe, header, items, shift, receipt), periods)
            sequences[name+("_receipt" if receipt else "_event")] = periods
    return sequences, list(capture.paired.reference_periods(items))


def summarize(name, family, report, sequences, refs, revisions):
    for index, epoch in enumerate(report["epochs"], 1):
        for profile, pair in epoch["paired"].items():
            dist = pair["relative"]
            record = dict(family=family, name=name, epoch=index, generation=epoch["generation"],
                          profile=profile, clocks=epoch["observed"]["clocks"], **pair["availability"])
            record.update(revisions)
            record["reference_override"] = ""
            if family in DISTURBANCES:
                clock, bpm = DISTURBANCES[family]
                refs[clock-1] = Fraction(2_500_000_000, bpm)
                record["reference_override"] = f"Clock {clock} planted {bpm} BPM"
                pair = dict(pair, reference=capture.paired.reference_scores(
                    sequences[profile], sequences["external"], refs))
            for threshold in (1000, 10000, 50000):
                key = f"over_{threshold}_ppm"
                record[key] = dist[key]
            for key in ("first", "episodes", "reference", "labels"):
                record[key] = json.dumps(pair[key], separators=(",", ":"), allow_nan=False)
            for key in ("trace", "external", "truth"):
                record[key+"_sha256"] = report["metadata"]["sha256"].get(key)
            for side, source in (("library", profile), ("external", "external")):
                fields = dict.fromkeys(budgets([], 1, 2))
                if family == "step":
                    label, = pair["labels"]
                    old, new, _ = label["parameters"]
                    fields = budgets(sequences[source][-label["clocks"]:], old, new)
                    if fields["half"] != label[side]["half"]:
                        raise ValueError(f"{name}: inconsistent halfway crossing")
                record.update({side+"_"+k: v for k, v in fields.items()})
            yield record


def run(exe, readings, private):
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=HERE, text=True).strip()
    revisions = dict(library_revision=revision, scorer_revision=revision,
                     reference_manifest_sha256=sha256((HERE/"reference-manifest.csv").read_bytes()).hexdigest(),
                     executable_sha256=sha256(exe.read_bytes()).hexdigest(),
                     driver_sha256=sha256(Path(__file__).read_bytes()).hexdigest())
    buf = io.StringIO()
    writer = None
    for name, family, data, truth in cases(private):
        external = (readings / (name+".readings")).read_bytes()
        try:
            result = capture.score(data, exe, external, truth)
        except ValueError as error:
            raise ValueError(f"{name}: {error}") from error
        sequences = refs = None
        if family == "step" or family in DISTURBANCES:
            sequences, refs = exact_sequences(data, external, exe)
        for record in summarize(name, family, result, sequences, refs, revisions):
            if writer is None:
                writer = csv.DictWriter(buf, fieldnames=list(record), lineterminator="\n")
                writer.writeheader()
            writer.writerow(record)
        del result
    if writer is None:
        raise ValueError("empty set")
    return buf.getvalue().encode("utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--readings", required=True, type=Path)
    parser.add_argument("--private-traces", type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    try:
        table = run(args.exe.resolve(), args.readings, args.private_traces)
        with args.out.open("xb") as stream:
            stream.write(table)
    except (ValueError, OSError) as error:
        parser.error(str(error))
