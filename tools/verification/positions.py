"""Try four adjacent resident stereo positions using the public reader contract."""
import argparse
import os
import shutil
from pathlib import Path
import tempfile

from measure import timed_run
from run import HERE, libraries, run


def build(directory):
    version = run("rustc", "-vV").stdout
    host = next(line.split()[1] for line in version.splitlines() if line.startswith("host:"))
    print(version.strip(), flush=True)
    artifacts, search = libraries(directory, host, "release", [])
    exe = directory / ("positions.exe" if os.name == "nt" else "positions")
    run("rustc", "--edition=2024", "--target", host, "-O", "-Csymbol-mangling-version=v0",
        *search, HERE / "positions.rs", "-Dwarnings",
        f"--emit=asm={directory / 'positions.s'},link={exe}",
        "--extern", f"transit_audio_resample={artifacts['transit_audio_resample']}")
    return exe


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--save", type=Path, help="keep the executable in a new directory")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        exe = build(Path(tmp))
        timed_run(exe)
        if args.save:
            args.save.mkdir()
            shutil.copy(exe, args.save / exe.name)
