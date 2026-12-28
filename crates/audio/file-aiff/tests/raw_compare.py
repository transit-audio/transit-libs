"""Compare raw AIFF reader traces with a separate baseline checkout."""

import argparse
import hashlib
from itertools import zip_longest
import os
from pathlib import Path
import subprocess
import tempfile

PACKAGE = Path(__file__).resolve().parents[1]


def record(package, directory, name, flags):
    library = directory / f"lib{name}.rlib"
    test = directory / (name + (".exe" if os.name == "nt" else ""))
    rustc = ["rustc", "--edition=2024", *flags]
    subprocess.run([*rustc, "--crate-type=lib", "--crate-name=transit_audio_file_aiff",
                    package / "src/lib.rs", "-o", library], check=True)
    subprocess.run([*rustc, "--test", PACKAGE / "tests/rawdiff28.rs", "--extern",
                    f"transit_audio_file_aiff={library}", "-o", test], check=True)
    path = directory / f"{name}.log"
    with path.open("wb") as output:
        subprocess.run([test, "--ignored", "--nocapture"], stdout=output, check=True)
    return path


def records(stream):
    for line in stream:
        if line.startswith(b"RD28|"):
            yield line.rstrip(b"\r\n") + b"\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path, help="root of the e455d9b checkout")
    parser.add_argument("--release", action="store_true")
    args = parser.parse_args()
    flags = ["-O"] if args.release else []
    with tempfile.TemporaryDirectory() as tmp:
        old = record(args.baseline / "crates/audio/file-aiff", Path(tmp), "old", flags)
        new = record(PACKAGE, Path(tmp), "new", flags)
        count = 0
        digest = hashlib.sha256()
        with old.open("rb") as a, new.open("rb") as b:
            for count, (before, after) in enumerate(zip_longest(records(a), records(b)), 1):
                if before != after:
                    raise SystemExit(f"record {count}: {before!r} != {after!r}")
                digest.update(before)
        if count != 189_108:
            raise SystemExit(f"incomplete or changed matrix: {count} records")
        print(count, digest.hexdigest())


if __name__ == "__main__":
    main()
