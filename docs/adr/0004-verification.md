# 0004 · Automated and consumer verification

Workspace builds can hide missing files and feature leaks. CI uses
`python tools/check.py` as the policy entry point. Check domain layout,
membership, required documentation, versions, licenses and permitted edges.
Inspect resolved graphs and flag platform math, backend bypasses, alternate
transforms, host-generated tables and unapproved fusion. Test rejection with
negative examples. Review macros, aliases and generated code manually where
static checks cannot prove compliance.

For each package inspect the archive, unpack and test it outside the workspace.
Build a separate minimal consumer with its own lockfile and profiles. Exercise
public APIs and bit fixtures. Resolve unpublished dependencies through an isolated
registry or equivalent package source honoring declared versions. Exclude workspace
patches, local dependency paths and inherited flags. Inspect normal dependencies
and features. Revisit whenever a violation escapes detection.

[0011](0011-execution-checks.md) adds shared native DSP execution checks.

[0022](0022-macos-capacity.md) schedules qualification by candidate tree.
