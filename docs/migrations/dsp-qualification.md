# Audio primitive qualification · 2026-12-20

The [audit](../architecture/dsp-review.md) pins Transit at `3cef88b1`.
The [three implementations](../adr/0010-audio-primitives.md) and their
regression tests were written separately from behavioral contracts.
An isolated Windows release probe compared them with the pinned routines.
The reference code stays outside this repository. The checked-in tests
run without Transit. These comparisons cover the traces below.

## Observed agreement

- **Smoothing** matched output bits, stored value bits and settling status
  over 27,001,170 steps. Each reference supplied its own f32 coefficient
  for 10, 20 and 30 ms at 44.1, 48, 96, 192 and 384 kHz. From 1, the
  target sequence was 0.45, 0, 1.25, −48, 0, NaN and 2 for 200,000, 31,
  7, 250,000, 250,000, 1 and 200,000 steps respectively. This leaves
  f64 processing, exp versus exp2, ramps and block advance with callers.
- **Biquad** matched output and both memory words after each of 1,000,000
  samples. The input alternated impulses, tails, NaN, infinity and a
  deterministic signal. Coefficients changed every 1,999 samples and
  state reset every 12,011. Filter design remains outside this comparison.
- **Integrated loudness** matched live gated counts and optional f32 LUFS
  bits at 4,800 chunk boundaries. Mapping an absent reading to −144 also
  matched offline LUFS bits. Each stereo and six-channel run at 44.1, 48
  and 96 kHz used 603,300 frames, a midpoint reset and repeated chunk sizes
  of 0, 1, 17, 257, 1,024, 4,096, 511 and 127. The probe supplied
  K-weighted samples and used weights [1, 1, 1, 0, 1.41, 1.41] for six
  channels. Recheck other layouts and values near histogram boundaries
  when integrating. The counter saturation limit was untested.

An external release probe using `stats_alloc` 0.1.10 counted zero allocations,
reallocations and frees during initialization, processing, measurement and
reset across 240,000 stereo frames. The stereo accumulator occupied 28,880
bytes on this host. Prepare it outside the audio callback.

## Initial timing limits at `768e4f2`

Windows 11 Pro, Ryzen 9 5900X, Rust 1.99.1 MSVC x86-64, release defaults.
Each cell gives minimum / median / median absolute deviation in ns per unit
after one warm-up. CPU load was sampled before and after each suite. These
loaded-host observations do not establish a callback budget.

| Operation | Transit | Library |
| --- | --- | --- |
| Settled step | 0.224 / 0.234 / 0.010 | 0.657 / 0.664 / 0.006 |
| Moving step | 2.412 / 2.477 / 0.027 | 2.465 / 3.006 / 0.024 |
| Weighted stereo frame | — | 2.722 / 3.886 / 0.149 |

Seven batches of 1,000,000 units, 39% to 49% load. Smoothing used 20 ms
at 48 kHz and changed the moving target every 512 steps. Inlining may
favor the local reference. Stereo input was constant ±0.125 at 48 kHz
with one reading per batch. K weighting was excluded.

| Biquad sample / block size | Transit | Library |
| --- | --- | --- |
| Active / 64 | 2.889 / 3.349 / 0.156 | 3.472 / 3.522 / 0.028 |
| Active / 512 | 2.739 / 2.844 / 0.106 | 3.441 / 3.583 / 0.097 |
| Silent / 64 | 2.199 / 3.023 / 0.294 | 3.561 / 3.603 / 0.021 |
| Silent / 512 | 2.043 / 3.094 / 0.104 | 3.454 / 3.500 / 0.037 |
| FIR / 64 | 2.976 / 3.084 / 0.108 | 3.471 / 3.556 / 0.019 |
| FIR / 512 | 2.812 / 3.042 / 0.189 | 3.451 / 3.483 / 0.032 |
| Identity / 64 | 1.900 / 3.094 / 0.169 | 3.451 / 3.577 / 0.075 |
| Identity / 512 | 2.351 / 3.033 / 0.156 | 3.481 / 3.563 / 0.056 |

Separate crates, nine batches of 1,048,576 samples, 57% to 49% load.
Each batch restored zero input for silence or `((73 * i) % 257) / 128.0 - 1`
otherwise. Active and silent used [0.1, 0.2, 0.3] and [−0.7, 0.12].
FIR averaged adjacent samples. Library medians were higher in all eight
cases.

## Quiet-host repeat

On a Ryzen 5 5600X running Windows 11 Home, the same three binaries
(verified by SHA-256) reproduced the trace matches and zero allocation
counts. CPU load sampled at 2%, 3% and 7% before the probes, between
timing suites and after the block benchmarks. Units and batch counts
are as above.

| Operation | Transit | Library |
| --- | --- | --- |
| Settled step | 0.216 / 0.216 / 0.000 | 0.324 / 0.384 / 0.049 |
| Moving step | 2.287 / 2.288 / 0.001 | 2.300 / 2.303 / 0.003 |
| Weighted stereo frame | — | 2.617 / 2.625 / 0.007 |
| Active / 64 | 2.678 / 2.681 / 0.003 | 3.328 / 3.331 / 0.002 |
| Active / 512 | 2.640 / 2.641 / 0.001 | 3.300 / 3.303 / 0.001 |
| Silent / 64 | 1.800 / 1.802 / 0.001 | 3.327 / 3.329 / 0.002 |
| Silent / 512 | 1.705 / 1.714 / 0.002 | 3.302 / 3.303 / 0.001 |
| FIR / 64 | 2.735 / 2.737 / 0.002 | 3.328 / 3.330 / 0.002 |
| FIR / 512 | 2.687 / 2.689 / 0.002 | 3.301 / 3.304 / 0.001 |
| Identity / 64 | 1.761 / 1.801 / 0.027 | 3.326 / 3.330 / 0.002 |
| Identity / 512 | 1.705 / 1.706 / 0.000 | 3.300 / 3.303 / 0.002 |

At 512 samples the median active biquad cost increased by 25% and the
silent cost by 93%. The difference persisted under low load. Keep the
existing processor path until the cost is understood and measured in
the actual filter chain. Moving smoothing differed by 0.015 ns per step.
Both machines used Windows x86-64. Other targets need separate timings.

## Biquad follow-up · paired memory cleanup

The initial loop masked each delay independently. The next output needs
the first delay. In the optimized x86-64 MSVC assembly, selecting the
pair together lets predictable paths bypass those masks. The arithmetic,
threshold, positive-zero cleanup and per-sample recovery stay unchanged.

The same 5600X ran all three versions in one release executable using the
block method above. CPU samples before the probes, before timing and
after timing were 8%, 4% and 0%. Each cell gives minimum / median / MAD
in ns per sample. Bursts use 256 active samples followed by 768 silent.
Tiny scales the active signal by 2e−25. Threshold uses deterministic
irregular input spanning ±6e−25 to provoke frequent cleanup changes.

| Input / block | Transit | Initial library | Paired |
| --- | --- | --- | --- |
| Active / 64 | 2.674 / 2.678 / 0.002 | 3.327 / 3.330 / 0.003 | 2.641 / 2.645 / 0.002 |
| Active / 512 | 2.639 / 2.642 / 0.002 | 3.300 / 3.304 / 0.004 | 2.638 / 2.642 / 0.003 |
| Silent / 64 | 1.799 / 1.801 / 0.002 | 3.327 / 3.331 / 0.004 | 1.623 / 1.627 / 0.002 |
| Silent / 512 | 1.703 / 1.707 / 0.001 | 3.303 / 3.304 / 0.001 | 1.532 / 1.533 / 0.001 |
| Fir / 64 | 2.739 / 2.743 / 0.003 | 3.327 / 3.329 / 0.001 | 2.722 / 2.724 / 0.002 |
| Fir / 512 | 2.690 / 2.694 / 0.004 | 3.301 / 3.304 / 0.001 | 2.686 / 2.689 / 0.002 |
| Identity / 64 | 1.799 / 1.811 / 0.010 | 3.326 / 3.331 / 0.002 | 1.624 / 1.626 / 0.001 |
| Identity / 512 | 1.706 / 1.715 / 0.008 | 3.302 / 3.304 / 0.002 | 1.531 / 1.534 / 0.002 |
| Bursts / 64 | 2.116 / 2.120 / 0.004 | 3.327 / 3.331 / 0.001 | 1.989 / 1.989 / 0.001 |
| Bursts / 512 | 2.034 / 2.037 / 0.001 | 3.302 / 3.304 / 0.002 | 1.917 / 1.922 / 0.005 |
| Tiny / 64 | 1.801 / 1.801 / 0.000 | 3.328 / 3.330 / 0.002 | 1.622 / 1.625 / 0.001 |
| Tiny / 512 | 1.706 / 1.734 / 0.013 | 3.300 / 3.304 / 0.003 | 1.532 / 1.541 / 0.003 |
| Threshold / 64 | 9.704 / 9.712 / 0.003 | 3.326 / 3.330 / 0.001 | 9.271 / 9.277 / 0.004 |
| Threshold / 512 | 9.671 / 9.678 / 0.004 | 3.300 / 3.305 / 0.002 | 9.231 / 9.249 / 0.006 |

At 512 samples the median fell 20% on active input and 54% on silence
relative to the initial library. Irregular input near the threshold cost
2.8 times as much as the initial library. That case still ran slightly
faster than Transit here. Include it in worst-case budget checks. Remeasure
on the target compiler and processor before changing an application.

The minimum compiler changed the comparison. Rust 1.90.0 on the same
5600X reproduced the bit matches but the irregular threshold case took
twice as long as Transit. Load samples were 6%, 9% and 10%. Selected
512-sample blocks used the same units, warm-up and batch counts.

| Input | Transit | Initial library | Paired |
| --- | --- | --- | --- |
| Active | 4.924 / 4.930 / 0.002 | 4.636 / 4.643 / 0.001 | 4.161 / 4.165 / 0.003 |
| Silent | 4.925 / 4.929 / 0.002 | 4.638 / 4.642 / 0.003 | 1.536 / 1.538 / 0.001 |
| Threshold | 4.926 / 4.930 / 0.002 | 4.636 / 4.642 / 0.004 | 9.978 / 9.992 / 0.004 |

Windows and Linux repeated the original comparisons and an additional
million biquad samples alternating 1,000-sample spans of threshold noise
and arbitrary f32 bit patterns. All outputs and both memories matched
Transit bit for bit. The Windows allocation probe again reported zero.
A separate cancellation test visits all four memory combinations, bringing
the integration test count to 18. The original matrix covered 17. The
extra test ran separately in debug and release on both compiler versions.

## Verification commands

On x86_64-pc-windows-msvc and x86_64-unknown-linux-gnu (WSL), use Rust
1.99.1, default features and warnings as errors for rustdoc. Run the
workspace checks below. The ARM check only compiles libraries. The
exhaustive gain sweep and FFT table printer remain ignored by default.

```sh
python tools/check.py
python tools/timecode_vectors.py
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo doc --workspace --no-deps --locked
cargo check --workspace --lib --target thumbv7em-none-eabihf --locked
cargo test --workspace --locked --release
cargo test --workspace --locked
python tools/consumers.py
```

Run the integration tests and package doctests separately on
both compilers. Include an ARM compile at the minimum Rust version.

```sh
cargo test -p transit-audio-smoothing -p transit-audio-biquad -p transit-audio-loudness --locked
cargo test -p transit-audio-smoothing -p transit-audio-biquad -p transit-audio-loudness --locked --release
cargo +1.90.0 test -p transit-audio-smoothing -p transit-audio-biquad -p transit-audio-loudness --locked
cargo +1.90.0 test -p transit-audio-smoothing -p transit-audio-biquad -p transit-audio-loudness --locked --release
cargo +1.90.0 check -p transit-audio-smoothing -p transit-audio-biquad -p transit-audio-loudness --locked --lib --target thumbv7em-none-eabihf
```
