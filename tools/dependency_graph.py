"""Generate portable graph data and Mermaid diagrams from the locked workspace."""
from graphlib import TopologicalSorter
import json
from pathlib import Path
import subprocess

OUTPUT = Path(__file__).resolve().parents[1] / "docs/architecture"


def extract(metadata):
    # Cargo IDs contain absolute paths. Export stable, versioned chart identifiers.
    packages = {p["id"]: p for p in metadata["packages"]}
    ids = {key: f'{p["name"]}@{p["version"]}' for key, p in packages.items()}
    if len(set(ids.values())) != len(ids):
        raise ValueError("Multiple sources for the same package and version")
    members = set(metadata["workspace_members"])
    nodes = []
    links = set()
    for node in metadata["resolve"]["nodes"]:
        key = node["id"]
        pkg = packages[key]
        nodes.append(dict(id=ids[key], name=pkg["name"], version=pkg["version"],
                          workspace=key in members, features=sorted(node["features"])))
        for dep in node["deps"]:
            for kind in dep["dep_kinds"]:
                links.add((ids[dep["pkg"]], ids[key], kind["kind"] or "normal", kind["target"] or ""))
    graph = {
        "nodes": sorted(nodes, key=lambda n: n["id"]),
        "links": [dict(source=s, target=t, kind=k, platform=p or None)
                  for s, t, k, p in sorted(links)],
    }

    # Only follow normal dependencies reachable from workspace members.
    dependencies = {n["id"]: set() for n in nodes}
    for source, target, kind, _ in links:
        if kind == "normal":
            dependencies[target].add(source)
    tiers = {}
    internal = {ids[key] for key in members}
    pending = list(internal)
    while pending:
        key = pending.pop()
        if key not in tiers:
            tiers[key] = None
            pending.extend(dependencies[key])
    for key in TopologicalSorter({k: dependencies[k] for k in tiers}).static_order():
        if key in internal:
            tiers[key] = 1 + max((tiers[d] for d in dependencies[key] & internal), default=-1)
    for node in nodes:
        node["production"] = node["id"] in tiers
        node["tier"] = tiers.get(node["id"])
    return graph


def diagram(graph, production):
    groups = {}
    for node in graph["nodes"]:
        if not production or node["production"]:
            tier = node["tier"] if production and node["workspace"] else -1
            groups.setdefault(tier, []).append(node)
    lines = ["~~~mermaid", "flowchart LR"]
    names = {}
    for tier, nodes in sorted(groups.items()):
        if production:
            lines.append('    subgraph external["External"]' if tier < 0 else f'    subgraph tier{tier}["Tier {tier}"]')
        for node in nodes:
            name = names[node["id"]] = f"n{len(names)}"
            label = node["name"]
            if not production or not node["workspace"]:
                label += f' {node["version"]}'
            shape = f'["{label}"]' if node["workspace"] else f'(["{label}"])'
            lines.append(("        " if production else "    ") + name + shape)
        if production:
            lines.append("    end")
    edges = {(e["source"], e["target"], e["kind"]) for e in graph["links"]
             if not production or e["kind"] == "normal"}
    arrows = {"normal": "-->", "dev": "-.->|dev|", "build": "-->|build|"}
    for source, target, kind in sorted(edges):
        if source in names and target in names:
            lines.append(f"    {names[source]} {arrows[kind]} {names[target]}")
    return "\n".join(lines + ["~~~"])


def generate(metadata, *, check):
    graph = extract(metadata)
    production = diagram(graph, True)
    readme = OUTPUT.parents[1] / "README.md"
    original = readme.read_text(encoding="utf8")
    start, end = "<!-- dependencies:start -->", "<!-- dependencies:end -->"
    if original.count(start) != 1 or original.count(end) != 1 or original.index(start) > original.index(end):
        raise ValueError("Expected one dependency diagram in README.md")
    updated = original.split(start)[0] + start + "\n" + production + "\n" + end + original.split(end)[1]
    page = f"""# Package dependencies

Arrows point from dependencies to their direct consumers. Rectangles are
workspace crates. Rounded nodes are external packages.

## Production

Tier 0 has no internal production dependencies. Each consumer sits one tier
above its highest internal dependency. External packages are shown separately.

{production}

## All dependencies

Dotted arrows mark development dependencies. Build dependencies carry
a build label.

{diagram(graph, False)}

## Reuse the graph

[Download the JSON](dependencies.json) for a charting library. Each node
has a versioned ID, a `production` flag and a `tier` (null for external packages).
Each link runs from a dependency (`source`) to its consumer (`target`).
The graph combines all targets and features from the locked workspace.
The JSON retains platform conditions and resolved features. A single
consumer may enable fewer features.

Run `python tools/dependency_graph.py` from the repository root after
dependency changes. Commit the README, this page and the JSON. `python tools/check.py`
checks them against Cargo metadata.
"""
    outputs = {readme: updated, OUTPUT / "dependencies.md": page,
               OUTPUT / "dependencies.json": json.dumps(graph, indent=2) + "\n"}
    for path, content in outputs.items():
        if check:
            if not path.is_file() or path.read_text(encoding="utf8") != content:
                raise ValueError(f"{path.name} is stale. Run python tools/dependency_graph.py")
        else:
            path.write_text(content, encoding="utf8", newline="\n")


if __name__ == "__main__":
    generate(json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--all-features", "--format-version", "1"])), check=False)
