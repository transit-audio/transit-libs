"""Record paired oldest-tap timings from the independent integration target."""
import math
import os
import platform
import statistics
import subprocess


def measure():
    print(platform.platform(), platform.machine(), os.cpu_count(), flush=True)
    subprocess.run(["rustc", "-vV"], check=True)
    command = ["cargo", "test", "--locked", "--release", "-p",
               "transit-audio-delay", "--test", "sample_benchmark"]
    subprocess.run([*command, "--no-run"], check=True)
    cells = {}
    for run in range(5):
        load = getattr(os, "getloadavg", lambda: "unavailable")()
        print("run", run, "load", load, "unpinned", flush=True)
        output = subprocess.check_output(
            [*command, "--", "--ignored", "--nocapture", "--test-threads=1"],
            text=True,
        )
        seen = set()
        for line in output.splitlines():
            if not line[:1].isdigit():
                continue
            fields = line.split(",")
            n, frames, prefix, samples, trials = map(int, fields[:5])
            key = n, frames
            if key in seen or (prefix, samples, trials) != (n - 1, 262144, 8):
                raise ValueError(line)
            seen.add(key)
            values = list(map(float, fields[5:]))
            if len(values) != 12 or not all(math.isfinite(x) and x > 0 for x in values):
                raise ValueError(line)
            for start in (0, 4, 8):
                group = values[start:start + 4]
                if group != sorted(group):
                    raise ValueError(line)
            cells.setdefault(key, []).append(values[10])
            print("delay", run, line)
        capacities = (1, 3, 8, 17, 64, 67, 512, 521, 4096, 4099,
                      16384, 16411, 65536, 65537)
        if seen != {(n, size) for n in capacities for size in (64, 512, 4096)}:
            raise ValueError("incomplete delay measurements")
    for key, ratios in sorted(cells.items()):
        print("paired median", *key, statistics.median(ratios))


def moving():
    command = ["cargo", "test", "--locked", "--release", "-p",
               "transit-audio-delay", "--test", "moving_benchmark"]
    subprocess.run([*command, "--no-run"], check=True)
    for run in range(5):
        print("moving load", getattr(os, "getloadavg", lambda: "unavailable")())
        data = subprocess.check_output(
            [*command, "--", "--ignored", "--nocapture", "--test-threads=1"],
            text=True,
        )
        seen = set()
        for line in data.splitlines():
            if not line[:1].isdigit():
                continue
            fields = line.split(",")
            n, block, _, count, taps, total, trials = map(int, fields[:7])
            key = n, block, taps
            if key in seen or trials != 8 or total != count * taps:
                raise ValueError(line)
            seen.add(key)
            values = list(map(float, fields[7:]))
            if len(values) != 8 or not all(math.isfinite(x) and x > 0 for x in values):
                raise ValueError(line)
            print("moving", run, line)
        if seen != {(n, b, t) for n in (8, 17, 64, 67, 512, 521, 4096, 4099)
                    for b in (64, 512) for t in (1, 4)}:
            raise ValueError("incomplete moving tap measurements")


if __name__ == "__main__":
    measure()
    moving()
