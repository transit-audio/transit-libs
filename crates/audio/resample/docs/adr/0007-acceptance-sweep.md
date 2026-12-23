# 0007 · Keep each acceptance tap together

The debug acceptance test spends most of its time advancing rotations
through four nested iterator pairs. The [reader bounds](0001-reader.md)
and both test profiles must stay intact. Changing profiles, omitting
debug checks or reducing the frequency grid would change the evidence.

In the test and convergence example only, keep each coefficient, current
complex phase and fixed complex rotation together. Traverse the same
taps in the same order. Store both old phase components before updating
either. Keep the exact expressions, grid, refinement and acceptance
checks. This replaces four temporary vectors with one. It adds one
coefficient copy per tap (at most 8 KiB extra for 1,024 taps). Production
storage and the allocation probe are unchanged. No consumer migration.

## Evidence

An isolated Windows x64 MSVC trial on a busy Ryzen 5900X with Rust
1.99.1 at 872f03a measured 177.95 s before and 47.91 s after in the
debug harness. These are single observations from different runs.
For an independent comparison of the two loops in release, record each
frequency index as a little-endian u64 followed by the little-endian
binary64 words of the real and imaginary response immediately before
the callback. Both acceptance runs passed. All 952,883,328 bytes
matched. The traces are development measurements and are not packaged.

Run the acceptance target in both profiles and repeat the full workspace
and archive checks. Reopen if a response differs, the grid changes, or
test runtime or peak storage regresses materially.
