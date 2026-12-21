"""Measure a live layout change and check allocation counts in a standalone binary."""
import os
from pathlib import Path
import tempfile

from measure import timed_run
from run import HERE, libraries, run


def build(directory):
    version = run("rustc", "-vV").stdout
    host = next(line.split()[1] for line in version.splitlines() if line.startswith("host:"))
    print(version.strip(), flush=True)
    # The reader's realtime test already resolves the locked allocator.
    # Link the counter only into this probe, never into the loudness package.
    artifacts, search = libraries(directory, host, "release", [], extra_targets=("--test", "realtime"))
    exe = directory / ("reset.exe" if os.name == "nt" else "reset")
    run("rustc", "--edition=2024", "--target", host, "-O", *search, HERE / "reset.rs",
        "-Dwarnings", "-o", exe, "--extern", f"stats_alloc={artifacts['stats_alloc']}",
        "--extern", f"transit_audio_loudness={artifacts['transit_audio_loudness']}")
    return exe


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        timed_run(build(Path(tmp)))
