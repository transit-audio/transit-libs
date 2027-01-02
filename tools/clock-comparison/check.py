"""Exercise S1 end to end with an identity control, never application estimates."""
import csv
from fractions import Fraction as F
import io
from pathlib import Path
import sys
import json
import shutil
from unittest.mock import patch
from tempfile import TemporaryDirectory

import compare
from compare import budgets, capture, sha256


def identity(data, exe):
    _, gen, items, shift = capture.parse(data, exe)
    lines = ["midi-reading 1 "+sha256(data).hexdigest()]
    reports = capture.replay(exe, f"midi-clock 1 {gen} 12 1250000", items, shift)
    stalled = False
    for r, report in zip(items, reports, strict=True):
        stalled |= report["stall"] != "-"
        if r.kind == "reopen":
            gen = r.fields[3]
            stalled = False
        if r.kind == "clock":
            choice = report["choice"].split(",")
            value = "/".join(choice[1:3]) if choice[0] == "current" else "-"
            lines.append(f"{gen} {r.fields[4]} {value} {int(stalled)}")
            stalled = False
    return ("\n".join(lines)+"\n").encode("ascii")


def refuses(action, reason):
    try:
        action()
    except ValueError as error:
        assert reason in str(error), error
    else:
        raise AssertionError(reason)


def corruptions(path):
    copy = path/"copy"
    shutil.copytree(compare.HERE/"fixtures", copy/"fixtures")
    manifest = copy/"manifest.csv"
    shutil.copy(compare.HERE/"manifest.csv", manifest)
    with patch.object(compare, "HERE", copy):
        for file, reason in [(manifest, "manifest"), (copy/"fixtures/steady-120.trace", "fixture"),
                             (copy/"fixtures/dropout.truth", "fixture")]:
            original = file.read_bytes()
            file.write_bytes(original+b" ")
            refuses(lambda: list(compare.cases(None)), reason+" digest mismatch")
            file.write_bytes(original)


def planted(path, exe):
    inputs = [c for c in compare.cases(None) if c[0] in (
        "millisecond", "gap-100ms", "dropout", "undeclared", "ramp-120-to-100", "step-120-144")]
    for name, family, data, _ in inputs:
        file = path/(name+".readings")
        lines = file.read_text().splitlines()
        if family == "step":
            for i in range(98, len(lines)):
                lines[i] = f"1 {i} - 0"
        elif name in ("gap-100ms", "dropout", "undeclared"):
            p = "25000000" if name == "dropout" else "62500000/3"
            for i in range(1, len(lines)):
                lines[i] = f"1 {i} {p} 0"
        else:
            lines[-1] = "1 768 - 0"
        file.write_bytes(("\n".join(lines)+"\n").encode())
        if name == "millisecond":
            seq, _ = compare.exact_sequences(data, file.read_bytes(), exe)
            for profile in ("line", "trigger"):
                assert seq[profile+"_event"][1] == 20_000_000
                assert seq[profile+"_receipt"][1] == 20_833_333
    with patch.object(compare, "cases", return_value=inputs):
        rows = list(csv.DictReader(io.StringIO(compare.run(exe, path, None).decode())))
    assert len(rows) == 24
    for r in rows:
        if r["name"] == "millisecond":
            assert [int(r[k]) for k in ("both","library_only","external_only","neither")] == [766,1,0,1]
            over = [int(r[f"over_{ppm}_ppm"]) for ppm in (1000,10000,50000)]
            assert over == ([6,2,0] if r["profile"].endswith("_receipt") else [0,0,0])
            assert json.loads(r["episodes"])[1]["reason"] == "start"
        elif r["family"] == "step":
            assert r["external_half"] == r["external_settled"] == ""
            assert all(r["external_"+k] == "False" for k in budgets([],1,2) if k not in ("half","settled"))
        elif r["family"] == "ramp":
            assert json.loads(r["labels"])[0]["parameters"] == [-10_000_000]
        else:
            grade = json.loads(r["reference"])["external"]
            assert grade["over_one"] == grade["over_five"] == 0
            assert grade["current"] == grade["eligible"] == int(r["clocks"])-1
            assert r["reference_override"].startswith("Clock 98 planted")
    step = next(c for c in inputs if c[1] == "step")
    seq, refs = compare.exact_sequences(step[2], (path/"step-120-144.readings").read_bytes(), exe)
    seq["external"] = seq["line_event"]
    with patch.object(compare, "cases", return_value=[step]), patch.object(
            compare, "exact_sequences", return_value=(seq, refs)):
        refuses(lambda: compare.run(exe, path, None), "inconsistent halfway")


def check(exe):
    def period(bpm):
        return F(2_500_000_000, bpm)

    assert not any(budgets([None]*30, 80_000_000, 100_000_000).values())
    for n in (3, 6, 12, 24):
        seq = [period(100)]*30
        seq[n-1] = seq[-1] = None
        b = budgets(seq, 80_000_000, 100_000_000)
        assert not b[f"available_at_{n}"] and not b["available_at_end"]

    for old in (80, 120):
        for n in (3, 4, 6, 7, 12, 13, 24, 25):
            seq = [period(old)]*(n-1)+[period((old+100)//2), None, period(99), period(101)]
            b = budgets(seq, old*10**6, 100_000_000)
            assert b["half"] == n and b["settled"] == n+2
            for limit in (3, 6, 12):
                assert b[f"half_by_{limit}"] == (n <= limit)
            for limit in (12, 24):
                assert b[f"settled_by_{limit}"] == (n+2 <= limit)
            for end in (None, period(101)-F(1, 10**15), period(99)+F(1, 10**15)):
                assert budgets(seq+[end], old*10**6, 100_000_000)["settled"] is None
    with TemporaryDirectory() as tmp:
        path = Path(tmp)
        for name, _, data, _ in compare.cases(None):
            (path/(name+".readings")).write_bytes(identity(data, exe))
        table = compare.run(exe, path, None)
        rows = list(csv.DictReader(io.StringIO(table.decode())))
        assert len(rows) == 160 and len({r["name"] for r in rows}) == 38
        assert sum(r["family"] == "step" for r in rows) == 40
        for r in rows:
            assert len(r["library_revision"]) == len(r["scorer_revision"]) == 40
            assert len(r["executable_sha256"]) == len(r["driver_sha256"]) == 64
            if r["family"] == "step":
                assert r["library_half_by_3"] == str(int(r["library_half"]) <= 3)
            assert sum(int(r[k]) for k in ("both", "neither", "external_only", "library_only")) == int(r["clocks"])
            if r["profile"] == "line_event":
                assert r["external_only"] == r["library_only"] == r["over_1000_ppm"] == "0"
                for k in budgets([], 1, 2):
                    assert r["library_"+k] == r["external_"+k]
        corruptions(path)
        planted(path, exe)
        (path/"steady-120.trace").write_bytes((compare.HERE/"fixtures/steady-120.trace").read_bytes())
        assert len(compare.run(exe, path, path).splitlines()) == 5
        (path/"steady-120.readings").write_bytes((path/"steady-60.readings").read_bytes())
        try:
            compare.run(exe, path, path)
        except ValueError as error:
            assert "SHA-256" in str(error)
        else:
            raise AssertionError("wrong external digest accepted")
        print("38 synthetic cases, 160 rows, identity control and mismatched private input checked")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("run without -O")
    check(Path(sys.argv[1]).resolve())
