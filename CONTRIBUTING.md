# Contributing to Transit Libraries

Use the [Transit contribution guidelines](https://github.com/transit-audio/transit/blob/main/CONTRIBUTING.md)
and [review process](https://github.com/transit-audio/transit/blob/main/docs/adr/0009-refutation-review-before-every-push.md)
for the libraries. Keep pull requests small and focused. Use American English.
Report one defect per issue with a minimal reproducer, toolchain, target and enabled features.

- Name crates `transit-*`. Keep Rust files within 1,500 lines. Return errors for
  invalid inputs. Keep production code free of panics and unsafe code.
- For a bug fix, show the regression test failing before the fix and passing after it.
  Never rerun a failure to get a pass or assert a wall-clock outcome.
- Record asset and fixture provenance in `ATTRIBUTION.md` when adding them.
- Check documentation links and run `git diff --cached --check`. Once Rust crates land,
  run formatting, Clippy with warnings denied, tests and the crate's compatibility checks
  on Windows and Linux before landing. Report what ran and what remains unverified.
- Review the diff in a fresh context before every push. Try to disprove the change,
  check the evidence and resolve blocking findings. Check CI after pushing.

By contributing you agree to license your work under MIT OR Apache-2.0.
