# FFT cost and four-butterfly experiment

**Keep the current FFT.** The first candidate worth repeating groups
independent butterflies within a stage. It helped at 4,096 points on
one host. The largest transforms showed less benefit and more variation.
The package's transform sizes, arithmetic and production code are unchanged.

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

Before adoption, repeat under low load on Windows, Linux and native
ARM64 with both compilers. Measure real and complex transforms in both
directions, including larger reused tables and the consumer's actual
sizes. Require unchanged pins, memory behavior and bounds. Keep the
scalar path available for comparison.
