"""Pin the portable columns of the actual S1 paired comparison with synthetic readings."""
import csv
from hashlib import sha256
import io
import json
from pathlib import Path
from tempfile import TemporaryDirectory

import compare
from check import identity


def measure(exe):
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        for name, _, data, _ in compare.cases(None):
            (folder / (name + ".readings")).write_bytes(identity(data, exe))
        result = compare.run(exe, folder, None)
    rows = list(csv.DictReader(io.StringIO(result.decode("utf-8"))))
    if len(rows) != 160 or len({row["name"] for row in rows}) != 38:
        raise ValueError("incomplete S1 comparison")
    for row in rows:
        for field in ("library_revision", "scorer_revision", "executable_sha256", "driver_sha256"):
            del row[field]
    return rows


def fingerprint(row):
    # Retain literal score strings (including JSON number spellings).
    return sha256(json.dumps(row, ensure_ascii=True, allow_nan=False).encode("ascii")).hexdigest()


def verify(rows, pins, directory):
    for row, expected in zip(rows, pins, strict=True):
        key = [row["name"], row["epoch"], row["profile"]]
        actual = fingerprint(row)
        if key + [actual] != expected:
            directory.mkdir(exist_ok=True, parents=True)
            (directory / "comparison.json").write_text(json.dumps(row, indent=2), encoding="ascii")
            raise ValueError(f"S1 paired score {key}: expected {expected}, got {actual}")


def check(exe, directory):
    rows = measure(exe)
    with (compare.HERE / "paired.csv").open(encoding="ascii", newline="") as file:
        pins = list(csv.reader(file))
    verify(rows, pins, directory)
    # Prove a change confined to the truth-scored field trips the same checker.
    index = next(i for i, row in enumerate(rows) if row["truth_sha256"] and row["family"] == "step")
    original = rows[index]
    field = "library_half"
    changed = dict(original, **{field: str(int(original[field] or "0") + 1)})
    with TemporaryDirectory() as tmp:
        try:
            verify([changed], [pins[index]], Path(tmp))
        except ValueError as error:
            if not str(error).startswith("S1 paired score"):
                raise
        else:
            raise AssertionError("missed truth score change")
    print(f"S1 paired and truth scores: {len(rows)} rows matched")
