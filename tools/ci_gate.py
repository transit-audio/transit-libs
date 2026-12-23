"""Check pre-merge CI coverage for an exact local commit or merge tree."""
import argparse
import json
import subprocess

from ci_plan import MAC, MSRV, TARGETS, prose_only

ROOT = "repos/transit-audio/transit-libs/actions/runs/"
WORKFLOWS = {"verify": "verify.yml", "compare": "native-dsp.yml"}


def api(path):
    return json.loads(subprocess.check_output(["gh", "api", ROOT + path]))


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def coverage(tree, run, jobs):
    require(run["conclusion"] == "success", "workflow did not pass")
    kind = next((k for k, v in WORKFLOWS.items()
                 if run["path"] == ".github/workflows/" + v), None)
    require(kind, "unexpected workflow")
    plans = [j for j in jobs if j["name"] == "plan" and j["conclusion"] == "success"]
    require(len(plans) == 1, "missing successful plan")
    prefix = f"Evidence {tree} "
    markers = [s["name"][len(prefix):] for s in plans[0]["steps"]
               if s["name"].startswith(prefix) and s["conclusion"] == "success"]
    require(len(markers) == 1, "missing or mismatched tree")
    phase = markers[0]
    events = {"pr": "pull_request", "prose": "pull_request",
              "full": "workflow_dispatch", "macos-msrv": "workflow_dispatch"}
    require(phase in events and events[phase] == run["event"], "invalid phase or event")
    required = set()
    for os in TARGETS[kind]:
        for rust in (MSRV, "stable"):
            late = os == MAC and rust == MSRV
            if phase == "full" or (phase == "pr" and not late) or (phase == "macos-msrv" and late):
                required.add(f"{kind} ({os}, {rust})")
    passed = {j["name"] for j in jobs if j["conclusion"] == "success"}
    require(required <= passed, f"missing {sorted(required - passed)}")
    return kind, phase


def complete(records, prose):
    for kind in WORKFLOWS:
        phases = {phase for k, phase in records if k == kind}
        require("full" in phases or {"pr", "macos-msrv"} <= phases
                or (prose and "prose" in phases), f"incomplete {kind} qualification")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", help="local landing commit or tree")
    parser.add_argument("runs", type=int, nargs="+")
    args = parser.parse_args()
    tree = subprocess.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", args.candidate + "^{tree}"],
        text=True).strip()
    base = subprocess.check_output(
        ["git", "rev-parse", "--verify", "origin/main"], text=True).strip()
    records = []
    for number in args.runs:
        run = api(str(number))
        data = api(f"{number}/jobs?per_page=100")
        require(len(data["jobs"]) == data["total_count"], "incomplete job list")
        records.append(coverage(tree, run, data["jobs"]))
    complete(records, prose_only(base, tree))
    print(f"Qualified tree {tree} against origin/main {base}")


if __name__ == "__main__":
    main()
