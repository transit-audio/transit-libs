"""Choose Cargo arguments for CI after check.py validates the workspace graph."""
import json
import os
from pathlib import Path, PurePosixPath
import subprocess

from check import PACKAGES


def affected(paths, graph):
    selected = set()
    for path in paths:
        file = PurePosixPath(path)
        if file.name == "Cargo.toml":
            return set(PACKAGES)
        for name, root in PACKAGES.items():
            if file.is_relative_to(root.as_posix()):
                selected.add(name)
                break
        else:
            if file.suffix != ".md" or not (file.parent == PurePosixPath(".") or file.is_relative_to("docs")):
                return set(PACKAGES)

    members = {node["id"]: node["name"] for node in graph["nodes"] if node["workspace"]}
    if set(members.values()) != set(PACKAGES):
        raise ValueError("workspace graph is stale")
    consumers = {name: set() for name in PACKAGES}
    for edge in graph["links"]:
        if edge["source"] in members and edge["target"] in members:
            consumers[members[edge["source"]]].add(members[edge["target"]])
    pending = list(selected)
    while pending:
        for name in consumers[pending.pop()] - selected:
            selected.add(name)
            pending.append(name)
    return selected


def changes(event, ref, base):
    if event == "pull_request" and base:
        comparison = f"{base}..HEAD"
    elif event == "push" and ref.startswith("refs/heads/") and ref != "refs/heads/main":
        comparison = "origin/main...HEAD"
    else:
        return None
    result = subprocess.run(
        ["git", "diff", "--name-only", "--no-renames", "-z", comparison, "--"],
        stdout=subprocess.PIPE, check=False,
    )
    if result.returncode:
        return None
    return [os.fsdecode(path) for path in result.stdout.split(b"\0") if path]


def arguments(paths):
    if paths is None:
        return "--workspace"
    graph = json.loads(Path("docs/architecture/dependencies.json").read_text(encoding="utf8"))
    names = affected(paths, graph)
    if names == set(PACKAGES):
        return "--workspace"
    return " ".join(f"-p {name}" for name in sorted(names))


if __name__ == "__main__":
    paths = changes(os.environ["GITHUB_EVENT_NAME"], os.environ["GITHUB_REF"], os.environ.get("PR_BASE"))
    args = arguments(paths)
    print("Tests:", args or "policy checks only")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf8") as output:
        print(f"args={args}", file=output)
