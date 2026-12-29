"""Plan CI from the checked-out tree. See ADR 0022."""
import json
import os
import re
import subprocess
import sys

# Only root-level review prose. Do not generalize to Markdown in packages.
PROSE = frozenset("docs/architecture/" + name + ".md" for name in (
    "dsp-review", "engineering-guidance", "extraction-review",
    "musical-time-review", "pcm-review", "primitive-review",
))
MAC = "macos-latest"
MSRV = "1.90.0"
DSP_ARCH = {
    "windows-latest": "x86_64",
    "ubuntu-latest": "x86_64",
    MAC: "aarch64",
    "ubuntu-24.04-arm": "aarch64",
}
TARGETS = {
    "verify": ("windows-latest", "ubuntu-latest", MAC),
    "compare": tuple(DSP_ARCH),
}


def prose_only(base, tip="HEAD"):
    if not re.fullmatch("[0-9a-f]{40}", base) or base == "0" * 40:
        return False
    try:
        raw = subprocess.check_output([
            "git", "diff", "--no-ext-diff", "--no-renames", "--name-only",
            "-z", base, tip, "--",
        ])
    except subprocess.CalledProcessError:
        return False
    if not raw.endswith(b"\0"):
        return False
    paths = set(raw.decode("utf-8", "surrogateescape").split("\0")[:-1])
    return bool(paths) and paths <= PROSE


def plan(kind, event, base, mode):
    if event == "workflow_dispatch":
        if mode not in ("full", "macos-msrv"):
            raise ValueError(mode)
        phase = mode
    elif event in ("push", "pull_request") and prose_only(base):
        phase = "prose"
    else:
        phase = "pr" if event == "pull_request" else "full"
    jobs = []
    for target in TARGETS[kind]:
        for rust in (MSRV, "stable"):
            deferred = target == MAC and rust == MSRV
            if phase == "full" or (phase == "pr" and not deferred) or (
                phase == "macos-msrv" and deferred
            ):
                row = {"os": target, "rust": rust}
                if kind == "compare":
                    row["arch"] = DSP_ARCH[target]
                jobs.append(row)
    return phase, jobs


if __name__ == "__main__":
    phase, jobs = plan(sys.argv[1], os.environ["GITHUB_EVENT_NAME"],
                       os.environ["BASE"], os.environ["MODE"])
    tree = subprocess.check_output(["git", "rev-parse", "HEAD^{tree}"], text=True).strip()
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf8") as out:
        print("phase=" + phase, file=out)
        print("tree=" + tree, file=out)
        print("matrix=" + json.dumps({"include": jobs}), file=out)
