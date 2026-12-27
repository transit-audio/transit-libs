# 0001 · Deterministic Fourier transforms

**Status** · Inherited from [Transit 0055](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/docs/adr/0055-portable-math.md) §2.7 and its FFT amendment.
[Transit 0054](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/docs/adr/0054-parametric-eq.md) decision 11 supplied the original requirements.

## Why

Two FFT planners can produce equally useful spectra while rounding butterfly
operations in different orders. The library needs a reproducible transform
whose caller can prepare storage before processing.

## Decision

Use the [iterative radix-2 implementation](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/src/fft.rs) for real and
complex data, both directions and both precisions. Accept powers of two from
256 through 524,288 inclusive. A request for 64 or 128 points is outside this
contract. Silently padding would change the frequency grid.

- [0004](0004-table-symmetry.md) supersedes only the independent evaluation
  of repeated reduced angles in the following rule.
  For a table covering size `N`, the caller provides `N/2` complex entries.
  Compute each angle independently using portable double-precision sine and
  cosine with the original octant reduction. Round once for an `f32` table.
  Use stride `N/n` for a supported smaller size `n`. Recurrence would accumulate drift.
- See [0003](0003-paired-stages.md) for the proposed traversal change.
  Keep the same butterfly order for each result with separate multiplies, additions and
  subtractions. No fused multiply-add, reassociation or CPU-selected algorithm.
- Complex transforms operate in place. The forward exponential has negative
  sign and no scaling. The inverse has positive sign and scales by `1/n`.
- Real forward writes exactly `n/2 + 1` bins from DC through Nyquist, with
  positive zero imaginary parts at both endpoints. Real inverse takes that
  spectrum, overwrites `n/2` complex scratch entries and returns `n` real samples.
- Allocate nothing. Reject unsupported sizes, inadequate tables and incorrect
  buffer lengths with the corresponding `FftError` before writing to buffers.

## Alternatives, verification and reopening

Keep the runtime planner in `rustfft` as a test and benchmark comparison only.
A fixed scalar order can cost throughput. Measure both directions and widths
with the [release benchmark](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/examples/fft_bench.rs) on the same host.

Check [shared bits](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/tests/fft_pinned.rs) across all 12 sizes and eight
combinations of width, direction and real or complex input family.
Exercise [textbook signals and error cases](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/tests/fft_textbook.rs)
and [allocation counting](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/tests/fft_no_alloc.rs).
For the [reference DFT cases](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/tests/fft_reference.rs), bound maximum
bin error relative to peak reference magnitude by `log2(n) * u`, where
`u` is half the precision's machine epsilon. Retain the
[round-trip, real/complex and rustfft comparisons](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/tests/fft_accuracy.rs)
at `2 * log2(n) * u` using their respective peak magnitudes. These ratios
apply to nonzero reference peaks. For a zero signal, check zero absolute
error directly to avoid dividing by zero.

Reopen before changing sizes, table construction, layout, scaling, arithmetic
order, dispatch or storage requirements. Require independent reference and
bit tests for every added size and preserve all existing pins during extensions.

Adapted from [math 0003](https://github.com/transit-audio/transit-libs/blob/7373ece8ccd88185cbdb39bb357e8b5dc3cccaa5/crates/math/docs/adr/0003-fourier-transforms.md).
