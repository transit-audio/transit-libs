"""Rebuild the native timing CSVs from their original GitHub job logs."""
import csv
import re
import json
import subprocess
import sys

RUNS = {"pair": 53151013322, "follow": 53152245418}
kind = sys.argv[1]
run = RUNS[kind]
prefix = "repos/transit-audio/transit-libs/actions/"


def get(endpoint):
    return subprocess.check_output(["gh", "api", prefix + endpoint]).decode("utf-8-sig")


def collect():
    rows = {}
    jobs = json.loads(get(f"runs/{run}/jobs"))["jobs"]
    for job in jobs:
        if not job["name"].startswith("power ("):
            continue
        if job["conclusion"] != "success":
            raise ValueError((job["name"], job["conclusion"]))
        mode = host = compiler = None
        for line in get(f"jobs/{job['id']}/logs").splitlines():
            text = line.partition(" ")[2]
            if re.match(r"^\S+ rustc 1\.", text):
                host, _, compiler, *_ = text.split()
            if text.startswith(("base ", "debug ", "tuned ")):
                mode = text.split()[0]
            if not text.startswith(kind + " "):
                continue
            _, *fields = text.split()
            assert mode in ("base", "tuned") and host and compiler
            key = (host, compiler, mode)
            if kind == "pair":
                key += tuple(map(int, fields[:3]))
            else:
                key += (fields[0], int(fields[1]), int(fields[2]))
            assert key not in rows
            rows[key] = [job["id"], *fields[3:]]
    assert len(rows) == {"pair": 1140, "follow": 1560}[kind]
    header = "set,width,tier" if kind == "pair" else "study,kernel,width"
    print(f"host,rust,build,{header},job,min,median,mad")
    writer = csv.writer(sys.stdout, lineterminator="\n")
    for key, values in sorted(rows.items()):
        writer.writerow([*key, *values])


if __name__ == "__main__":
    collect()
