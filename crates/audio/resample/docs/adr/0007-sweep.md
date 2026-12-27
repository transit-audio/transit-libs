# 0007 · Index the frequency sweep in tap order

The [reader acceptance bounds](0001-reader.md) apply in debug and
release, both in the workspace and in the unpacked package. Constructing
nested iterator pairs at every frequency is costly without optimization.

Use one tap index to read the coefficient, both phase components and
both rotation components. Check the four phase and rotation lengths
against the coefficient count before the frequency loop. Read both
old components before advancing either. This keeps the same four
allocations and preserves the order of every product and sum. The
shared convergence example retains its density of two. The library,
consumer API, build profiles and qualification schedule stay unchanged.

[Grouping each tap into one record](https://github.com/transit-audio/transit-libs/issues/23#issuecomment-8041923703)
sped up debug runs but raised release time by up to 41% on ARM64.
Keeping the arrays separate avoids copying coefficients and retains
the release loop's memory access pattern. Shortening the sweep or
moving checks out of debug would remove coverage.

## Qualification

Compare each frequency index and both binary64 response words before
the callback. Also compare run descriptors, refinement records and
named-rate results. A Windows x64 MSVC comparison with Rust 1.99.1
matched all 39,703,472 responses, 85,008 runs, 35 refinements and
17 named-rate records in both profiles against `ee45c31`.
[Separate and shared executables](https://github.com/transit-audio/transit-libs/actions/runs/51854335439)
put the Linux ARM64 release difference below 0.2% on Rust 1.90.0
and 1.101.0 in these trials.

Require native paired comparisons and the full package and workspace
checks before landing. Reopen if a response, refinement or named result
changes, or a release slowdown repeats outside the control variation.
No migration is needed.
