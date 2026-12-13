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

By contributing you agree to license your work under MIT OR Apache-2.0.
