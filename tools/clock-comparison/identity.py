"""Check public S1 replies and complete library-only score reports, byte for byte."""
import csv
import json
from hashlib import sha256
from pathlib import Path
import subprocess
import sys
from types import SimpleNamespace
from unittest.mock import patch

from compare import HERE, capture, cases
import truth_gate

PINS = HERE / "identity.csv"
REPORT = "0da985bd610cd4506bc55f6da13e64f18ddb4a0646746bb592825563deeceb2b"
NATIVE = "b5d37601708c694cae5f8e1d73d744b67483b25398cf55e5b2974bb90366c6d3"


def inputs():
    rows = list(cases(None))  # Verifies the manifest and each trace and truth digest.
    names = {name for name, *_ in rows}
    expected = {name + ".trace" for name in names}
    expected.update(name + ".truth" for name, _, _, truth in rows if truth is not None)
    actual = {p.name for p in (HERE / "fixtures").iterdir()}
    if len(rows) != 38 or len(names) != 38 or actual != expected:
        raise ValueError(f"S1 inventory changed: {sorted(actual ^ expected)}")
    return sorted(rows, key=lambda row: row[0] + ".trace")


def measure(exe, data):
    replies = []

    def record(*args, **kwargs):
        result = subprocess.run(*args, **kwargs)
        stream = result.stdout.replace(b"\r\n", b"\n")
        replies.append(len(stream).to_bytes(8, "big") + stream)
        return result

    # Observe validation and all four replays without altering the parser.
    with patch.object(capture, "subprocess", SimpleNamespace(run=record)):
        report = capture.score(data, exe)
    if len(replies) != 5:
        raise ValueError(f"expected five native streams, got {len(replies)}")
    return b"".join(replies), (json.dumps(report, allow_nan=False) + "\n").encode("ascii")


def verify(rows, pins, replay, directory):
    if [r[0] for r in rows] != [r[0] for r in pins]:
        raise ValueError("S1 identity case order or membership changed")
    totals = (sha256(), sha256())
    for (name, _, data, _), (_, native, report) in zip(rows, pins, strict=True):
        streams = replay(data)
        for layer, body, digest, total in zip(("native", "report"), streams,
                                              (native, report), totals, strict=True):
            actual = sha256(body)
            if actual.hexdigest() != digest:
                directory.mkdir(parents=True, exist_ok=True)
                for ext, payload in zip(("bin", "json"), streams, strict=True):
                    (directory / f"{name}.{ext}").write_bytes(payload)
                raise ValueError(f"{name} {layer}: expected {digest}, got {actual.hexdigest()}")
            total.update(actual.digest())
    result = tuple(t.hexdigest() for t in totals)
    print(f"S1 cases={len(rows)} native={result[0]} report={result[1]}")
    if result != (NATIVE, REPORT):
        raise ValueError("S1 aggregate mismatch")


def controls():
    from tempfile import TemporaryDirectory

    rows = [("probe", "", b"", None)]
    pins = [("probe", sha256(b"a").hexdigest(), sha256(b"b").hexdigest())]
    with TemporaryDirectory() as tmp:
        for sample, reply, reason in [
            ([], (b"a", b"b"), "membership"),
            (rows, (b"A", b"b"), "probe native:"),
            (rows, (b"a", b"B"), "probe report:"),
        ]:
            try:
                verify(sample, pins, lambda _: reply, Path(tmp))
            except ValueError as error:
                if reason in str(error):
                    continue
                raise
            raise AssertionError(f"missed {reason}")


if __name__ == "__main__":
    exe = Path(sys.argv[1])
    if sys.platform == "win32" and not exe.suffix:
        exe = exe.with_suffix(".exe")
    exe = exe.resolve(strict=True)
    print(sys.version, subprocess.check_output(["rustc", "-vV"], text=True))
    controls()
    with PINS.open(encoding="ascii", newline="") as file:
        pins = list(csv.reader(file))
    verify(inputs(), pins, lambda data: measure(exe, data), Path("target/s1-difference"))
    truth_gate.check(exe, Path("target/s1-difference"))
