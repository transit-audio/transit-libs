# Contributing to Transit Libraries

Check existing issues and open changes first. Report one defect per issue with
a minimal reproducer, compiler, target and features. Use American English.
Read the [root instructions and test commands](AGENTS.md) and the instructions
in each affected directory.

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

## CI scope

On branches and pull requests, CI tests changed crates and their transitive
consumers across all six compiler and OS combinations. Package documentation
counts as a change. Repository Markdown alone runs policy checks. Shared
inputs, main and manual runs use the full workspace. See the
[selection decision](docs/adr/0008-affected-crates.md).

Run `python tools/test_affected.py` to check selection. To test a single
unpacked package and isolated consumer, use
`python tools/consumers.py -p transit-audio-gain`. Repeat `-p` for more
packages. The default still tests all packages.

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
