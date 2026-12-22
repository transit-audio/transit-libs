# FFT cost and four-butterfly experiment

**Keep the current FFT.** Grouping four butterflies helped some forward
transforms but regressed other sizes and directions. The first experiment
below measures one host. The final section compares ten builds.

## Reproduce the baseline

On x86-64 Windows MSVC with Rust 1.99.1, run the following commands
once with default flags and again with `RUSTFLAGS="-C target-feature=+avx2"`
on capable hardware. Use separate target directories.

```sh
cargo bench --locked -p transit-math-fft --bench fft
cargo test --locked -p transit-math-fft --release
```

The [benchmark](../../crates/math/fft/benches/fft.rs) reports minimum,
median and median absolute deviation (MAD) over five batches after warm-up.
Preparation, complex forward and inverse, and real forward and inverse
are separate. Complex transforms include the input copy. The rustfft
column measures complex forward only. The reference can choose different
instructions and does not define the [numerical contract](../../crates/math/fft/docs/adr/0001-fourier-transforms.md).

On a Ryzen 9 5900X the 4,096-point binary32 complex forward took
65.469 / 71.809 / 2.909 µs by default and 46.406 / 62.069 / 7.385 µs
in a second build allowing AVX2. CPU load was 21% → 17% and 16% → 12%
respectively. Between-build variability makes this insufficient evidence
of vector execution. Transit at c9959eae uses rustfft in
`crates/dsp/src/spectrum.rs` and `crates/dsp/src/pitch_detect.rs`.
Do not infer application speedups.

## What took time

In a separate Windows release probe, isolate the complex forward stages
from library revision 6dfb89f. Use the benchmark input and a prepared
same-size table. Rotate five cases each batch. Each case starts by
copying the same input. Time the copy alone, bit reversal alone after
the copy, butterflies alone after the copy, full original and full
candidate. Use 2,097,152 / N calls per case, one warm-up batch and seven
timed batches. Exclude inverse scaling and table construction.

In the AVX2-enabled build at N = 4,096 (binary32), copy took 7.52 µs,
copy and permutation 12.71 µs, copy and butterflies 40.23 µs and the
whole original 43.16 µs. The butterfly loop is the first target. These
overlapping timings cannot be added. At N = 524,288 permutation plus
copy alone took 2.51 ms out of 11.68 ms for the whole original.

## Candidate and checks

1. Keep bit reversal and the increasing radix-2 stage lengths. Split
   each exact block of the stage length into equal mutable halves.
2. For half lengths one and two, zip the halves with the twiddle table
   stepped by the original stride. For larger halves, pair groups of
   four from the low and high slices. Each such half is divisible by four.
3. Gather four twiddles at indices `(4 * group + lane) * stride` into
   an array before running the fixed four-lane loop. Apply exactly the
   original complex multiply and add/subtract to each pair. Do not fuse
   operations or change inverse scaling.
4. Compare against the original on identical input and run the package
   suite with the candidate substituted in a temporary copy. Both
   default and AVX2-enabled release suites passed on Windows, including
   the pinned transforms, reference DFT, shared tables, rejection and
   allocation tests. The table printer remains ignored.

A split-and-zip trial without grouping still emitted scalar multiplies.
With grouping, stepping the AVX2-enabled executable through the measured
candidate confirmed `vmulps` and `vmulpd` on **128-bit XMM registers**.
Timing was separate. No new ISA requirement follows.

## Measured complex forward

Microseconds per call, minimum / median / MAD. CPU load sampled at
both ends was 37% → 23% for baseline flags and 25% → 29% for AVX2.
Compare adjacent columns within each build. Treat these as exploratory.

| Build | Precision | N | Original | Grouped |
| --- | --- | ---: | ---: | ---: |
| Baseline | f32 | 4,096 | 45.955 / 46.329 / 0.374 | 42.399 / 43.065 / 0.666 |
| Baseline | f64 | 4,096 | 63.735 / 64.344 / 0.609 | 53.323 / 53.836 / 0.513 |
| AVX2 | f32 | 256 | 1.583 / 1.596 / 0.013 | 1.140 / 1.154 / 0.008 |
| AVX2 | f32 | 4,096 | 42.948 / 43.161 / 0.134 | 31.567 / 31.735 / 0.168 |
| AVX2 | f32 | 65,536 | 875.722 / 882.228 / 6.347 | 708.756 / 724.291 / 15.534 |
| AVX2 | f32 | 524,288 | 11158.875 / 11681.225 / 518.800 | 10656.050 / 11476.225 / 454.150 |
| AVX2 | f64 | 4,096 | 60.420 / 61.094 / 0.147 | 52.430 / 52.758 / 0.213 |

## Cross-build results · 2026-12-21

Run `python tools/verification/fft.py --grouped --qualify` and repeat with
`--avx2` on supported x86-64 hardware. The [runner](../../tools/verification/README.md)
compares output bits before timing and reports minimum, median and MAD
over seven alternating pairs. Complex timing includes input restoration.
Preparation and allocations are outside the timed loop.

The [study record](https://github.com/transit-audio/transit-libs/issues/5)
includes host load and per-build results. Eight Ryzen 5 5600X builds cover
Windows and WSL2, Rust 1.90.0 and 1.99.1, default and AVX2 flags. Two
[native Linux ARM64 builds](https://github.com/transit-audio/transit-libs/actions/runs/50825900892)
use default flags with 1.90.0 and 1.100.1. All ten passed 264 bit comparisons
each. Match rows by precision, length, table capacity and operation.
Of 264 distinct rows, 100 had a lower paired median in all ten builds.
This count applies no significance threshold.

For f32 complex transforms with exact-size tables, take the minimum and
maximum across builds of each reported median grouped/original ratio.
Below 1 favors grouping.

| Length | Forward range | Faster builds | Inverse range | Faster builds |
| ---: | ---: | ---: | ---: | ---: |
| 4,096 | 0.753–0.996 | 10/10 | 0.684–1.125 | 9/10 |
| 8,192 | 0.773–0.989 | 10/10 | 0.720–1.124 | 9/10 |
| 16,384 | 0.842–1.104 | 7/10 | 0.827–1.119 | 6/10 |

At 16,384 the Windows forward ratio reached 1.104 with Rust 1.90.0
and AVX2 and 1.072 with 1.99.1 and default flags. Transit e55aa592 uses
8,192 and 16,384 in `crates/dsp/src/pitch_detect.rs` and 16,384 in
`crates/dsp/src/plugins/resonator_preview.rs`. These consumers use
rustfft. The table compares two Transit Libraries kernels only.

[Execution traces](https://github.com/transit-audio/transit-libs/actions/runs/50827985348)
on Neoverse-N2 reached packed multiplies in both directions and precisions
on 1.90.0. On 1.100.1 the forward probe found no matching instruction and
the inverse hits were in the final scale loop. Those hits cannot establish
a SIMD speedup in the butterflies. Require an end-to-end comparison against
the actual caller before reconsidering production grouping.
