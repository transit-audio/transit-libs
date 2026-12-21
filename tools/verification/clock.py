"""Check device clock allocations and time reads, rolling fits and step recovery."""
import os
from pathlib import Path
import tempfile

from measure import timed_run
from run import HERE, libraries, run


def build(directory):
    version = run("rustc", "-vV").stdout
    host = next(line.split()[1] for line in version.splitlines() if line.startswith("host:"))
    print(version.strip(), flush=True)
    artifacts, search = libraries(directory, host, "release", [], extra_targets=("--test", "realtime"))
    clock = f"transit_time_device_clock={artifacts['transit_time_device_clock']}"
    control = directory / ("replay-test.exe" if os.name == "nt" else "replay-test")
    run("rustc", "--edition=2024", "--target", host, "--test", HERE.parent / "device-clock-replay/main.rs",
        "-Dwarnings", "-o", control, "--extern", clock)
    print(run(control).stdout)
    exe = directory / ("clock.exe" if os.name == "nt" else "clock")
    run("rustc", "--edition=2024", "--target", host, "-O", *search, HERE / "clock.rs",
        "-Dwarnings", "-o", exe, "--extern", f"stats_alloc={artifacts['stats_alloc']}",
        "--extern", clock)
    return exe


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        timed_run(build(Path(tmp)))
