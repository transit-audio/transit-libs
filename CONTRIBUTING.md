# Contributing to Transit Libraries

Check existing issues and open changes first. Report one defect per issue with
a minimal reproducer, compiler, target and features. Use American English.
Read the [root instructions and test commands](AGENTS.md) and the instructions
in each affected directory.

Use the [engineering guidance](docs/architecture/engineering-guidance.md)
to scope a change, define its contract and plan independent verification.

Keep changes small and independently buildable. Separate moves, behavior changes
and generated updates. Use explicit commit paths. Name packages `transit-*`,
keep Rust files within 1,500 lines and handle invalid inputs without panics.
Preserve documented special values. Keep production code free of unsafe code.
Document fixture provenance and regeneration beside the data and record new
third-party assets and their terms in `ATTRIBUTION.md`.

For fixes, demonstrate the regression before and after. Investigate failures
before running again. Never weaken tolerances, skip tests or use wall-clock
assertions to obtain a pass. Run the root checks on Windows and Linux before
landing code and meet the [numerical gates](docs/architecture/numerics.md).
Check documentation links and `git diff --cached --check`. Report evidence
and gaps in the pull request.

Before every push, review the diff in a fresh context, try to disprove the
change and resolve blocking findings. Check CI after pushing. A passing build
does not authorize publication.

## Native checks before landing

[ADR 0022](docs/adr/0022-macos-capacity.md) separates PR feedback from
landing. A green PR alone does not qualify code. Batch related edits
before pushing. A newer run supersedes the same workflow, event, ref and
mode. Retry only failed jobs after checking the cause.

1. Both workflows run for PRs. They test stable on macOS and both Rust
   versions elsewhere. Only the [listed prose](tools/ci_plan.py) retains
   just the Linux policy and link checks.
2. Fetch the current base. For a PR, compute the proposed tree with
   `git merge-tree --write-tree origin/main HEAD` on the PR branch.
   Stop on conflicts. Use a branch containing that exact tree for manual
   qualification. If the PR checks passed for that tree, complete both
   remaining macOS jobs before merging.

   ~~~sh
   gh workflow run verify.yml --ref BRANCH -f mode=macos-msrv
   gh workflow run native-dsp.yml --ref BRANCH -f mode=macos-msrv
   ~~~

3. For standalone branches or changed integration trees use both commands
   without `-f mode=macos-msrv`. Default full runs include the extra studies.
   For a prose-only PR use the two PR runs alone.
4. Fetch again. Recompute the intended tree, check the run IDs with
   `python tools/ci_gate.py TREE RUN_ID RUN_ID ...` and review the diff.
   Stop on missing evidence. Merge only that tested tree and verify the
   resulting tree. Main runs both compilers for non-prose changes.
   Keep release and adoption checks separate.

## Dependency updates

[Dependabot](.github/dependabot.yml) checks Cargo dependencies and GitHub
Actions on Mondays. Review each proposed update before merging. For Cargo,
inspect the lockfile, features, licenses and affected callers. Regenerate the
[dependency diagrams](docs/architecture/dependencies.md) with
`python tools/dependency_graph.py` and include the resulting changes in the PR.

A version proposal can fail CI until the graph and approved versions match.
For libm, follow the [portable arithmetic decision](crates/math/portable/docs/adr/0001-portable-arithmetic.md).
Keep the exact pin. Review numerical evidence before changing the version
checks in `tools/check.py` and `tools/consumers.py`. Run the
[workspace checks](AGENTS.md) and `python tools/consumers.py` before merging.

By contributing you agree to license your work under MIT OR Apache-2.0.
