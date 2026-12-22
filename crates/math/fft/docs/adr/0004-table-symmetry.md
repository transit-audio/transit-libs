# 0004 · Reuse identical reduced angles

This supersedes only the repeated evaluation of identical angles in
[0001](0001-fourier-transforms.md). A table of size N/2 uses N/8 + 1
distinct reduced angles. Evaluate each once using the original binary64
expression and portable sine and cosine. Directly write all entries
that use that angle. Avoid recurrence, scratch storage and new bounds on
the public scalar trait. No caller migration is required.

Let O = N/8. For 0 < k < O the four indices are k, 2O − k, 2O + k
and 4O − k. Their pairs are (c,s), (s,c), (−s,c) and (−c,s).
At zero write only indices 0 and 2O. This preserves positive zero at
the quarter turn and avoids writing beyond the table. At O write only
O and 3O. Keep the cosine in the real component at both diagonals.
The rounded sine and cosine need not agree there. Apply each sign
before converting components to the requested precision.

This trades sequential stores for four contiguous runs in opposite
directions. Check preparation cost separately from transforms. Compare
every component bit at every size and both precisions against the old
per-index rule. Preserve transform pins, independent accuracy, reuse,
invalid-input atomicity and allocation tests. Reopen for any mismatch,
material setup regression, new scalar type or change to supported sizes.

## Qualification

The [per-index check](../../tests/fft_twiddles.rs) folds each index
about the nearest axis. It compares 524,160 entries per precision at
the 12 supported sizes and all 66 smaller-size reuse pairs. It shares
the portable backend with production. Separate accuracy tests compare
transforms with independent references.

Windows x64 MSVC, Ryzen 9 5900X, default features, optimized libraries
at `66c0881` and this change linked into one caller. Alternate 12 pairs
after warmup on one logical processor. Each observation times one
524,288-point table fill with preallocated output. Times in microseconds
give minimum / median / median absolute deviation. The host was busy
and the ratios are specific to this experiment.

| Rust | Host busy | Type | Original | Reusing angles |
| --- | ---: | --- | ---: | ---: |
| 1.99.1 | 86% | f32 | 2775 / 3228 / 240 | 463 / 521 / 51 |
| 1.99.1 | 86% | f64 | 2801 / 2964 / 128 | 485 / 703 / 38 |
| 1.90.0 | 84% | f32 | 2499 / 3173 / 434 | 637 / 696 / 58 |
| 1.90.0 | 84% | f64 | 2953 / 3592 / 156 | 612 / 864 / 22 |

For separate checkout measurements use
`cargo bench --locked -p transit-math-fft --bench fft` and compare the
table preparation column. Reusing a prepared table incurs no setup cost.
