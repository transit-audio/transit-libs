"""Exercise S1 end to end with an identity control, never application estimates."""
import csv
from fractions import Fraction as F
import io
from pathlib import Path
import sys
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


def check(exe):
    def period(bpm):
        return F(2_500_000_000, bpm)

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
        assert sum(bool(r["library_half_by_3"]) for r in rows) == 40
        for r in rows:
            assert sum(int(r[k]) for k in ("both", "neither", "external_only", "library_only")) == int(r["clocks"])
            if r["profile"] == "line_event":
                assert r["external_only"] == r["library_only"] == r["over_1000_ppm"] == "0"
                for k in budgets([], 1, 2):
                    assert r["library_"+k] == r["external_"+k]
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
