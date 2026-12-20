# SIMD feasibility · 2026-12-20

This records the initial experiments. See [channel processing qualification](channel-processing.md)
for the subsequent safe Rust implementations and retests.

Prioritize a four-channel biquad trial in the legacy EQ workload. Keep
the scalar API. The [consumer audit](../architecture/dsp-review.md)
pins Transit at `3cef88b1`. The baseline here is Transit Libraries
`ad5d7ab`. The experimental Rust code stayed outside both repositories.
No production dispatch or dependency changes were made.

## What can run in parallel?

- Legacy EQ processes 32-frame segments of separate channel buffers with
  the same coefficients. Four channels can advance together. Stages
  within a channel are serial. Dynamics can similarly filter independent
  sidechain inputs before taking their peak, with missing inputs handled
  by the caller. Reverb has only two low-cut filters.
- A separate interleaved stereo trial on the 5600X took 2.32 versus
  2.48 ns per channel-sample on active audio but 2.33 versus 1.43 on
  silence (medians, Rust 1.99.1, 512 frames, load 9% to 6%). Keep
  stereo separate from the four-channel recommendation.
- Loudness has independent channel sums. Substituting zero for nonfinite
  samples before widening lets the inner loop square every lane. Preserve
  the ordered f64 sums and final channel reduction.
- Stereo resampling can buffer four successive pairs of products while
  adding each pair in tap order. The extra work lost at every rate in the
  repeat below. Reject this implementation. This does not rule out
  vectorizing independent output positions.

## Paired measurements

Windows 11 Home, Ryzen 5 5600X, x86-64 MSVC release defaults. CPU load
before and after the full suite was 17% and 0% with Rust 1.99.1, 5% and
8% with 1.90.0. One warm-up and nine timed batches per case, baseline
first. Cells give minimum / median / median absolute deviation in ns.
The 1.90.0 column gives baseline and candidate medians. No pinned cores.

| Work per unit | 1.99.1 baseline | 1.99.1 candidate | 1.90.0 medians |
| --- | --- | --- | --- |
| Biquad, frames 32 | 2.588 / 2.596 / 0.008 | 1.153 / 1.155 / 0.002 | 3.914 → 1.205 |
| Biquad, frames 512 | 2.734 / 2.742 / 0.002 | 1.078 / 1.093 / 0.008 | 4.255 → 1.129 |
| Loudness, channels 1 | 0.676 / 0.676 / 0.000 | 0.891 / 0.892 / 0.001 | 0.677 → 0.677 |
| Loudness, channels 2 | 0.897 / 0.900 / 0.002 | 0.677 / 0.678 / 0.000 | 1.111 → 0.683 |
| Loudness, channels 3 | 1.331 / 1.331 / 0.001 | 0.899 / 0.900 / 0.000 | 1.360 → 0.897 |
| Loudness, channels 4 | 2.699 / 2.708 / 0.006 | 0.903 / 0.904 / 0.000 | 2.695 → 0.909 |
| Loudness, channels 6 | 3.284 / 3.320 / 0.019 | 2.677 / 2.679 / 0.002 | 3.303 → 2.689 |
| Loudness, channels 8 | 3.745 / 3.764 / 0.006 | 3.088 / 3.107 / 0.016 | 3.767 → 3.107 |
| Loudness, channels 16 | 7.452 / 7.475 / 0.010 | 5.367 / 5.392 / 0.018 | 7.260 → 4.832 |
| Loudness, channels 64 | 29.851 / 29.993 / 0.101 | 19.712 / 19.836 / 0.084 | 30.544 → 18.755 |
| Reader, rate 0.919 | 81.586 / 81.848 / 0.189 | 162.543 / 163.470 / 0.488 | 83.350 → 159.436 |
| Reader, rate 1.088 | 121.362 / 121.411 / 0.024 | 125.482 / 125.574 / 0.049 | 107.135 → 126.715 |
| Reader, rate 2.000 | 108.093 / 108.191 / 0.098 | 310.443 / 311.890 / 0.818 | 111.774 → 299.402 |
| Reader, rate 3.700 | 291.345 / 293.530 / 1.447 | 358.978 / 360.455 / 0.946 | 310.199 → 371.600 |
| Reader, rate 8.000 | 281.073 / 289.038 / 3.149 | 1104.510 / 1107.892 / 3.381 | 302.960 → 1080.524 |

### Inputs and checks

- **Biquad, per channel-sample.** Four planar buffers, 131,072 frames
  plus a two-frame tail starting at offset one. Both timings include
  restoring input buffers. The candidate gathers four samples, processes
  the same section with separate delay arrays and scatters results.
  MSVC-target assembly showed packed multiplies. Coefficients were
  [0.1, 0.2, 0.3] and [−0.7, 0.12]. Active input was
  `((73 * (i + 17 * channel)) % 257) / 128.0 - 1`. Output bits matched
  at both block sizes. This timed one section without EQ gain or redesign.
- **Loudness, per frame.** Same active input, 48 kHz, unit weights,
  131,072 frames and one integrated reading per batch. A separate trace
  inserted NaN, infinity, negative zero or the smallest positive subnormal
  every 211 frames. Counts and optional reading bits matched at each
  100 ms boundary. The mono regression on stable rules out a blanket
  change. Keep the existing path pending more evidence.
- **Reader, per stereo output frame.** Interleaved 65,536-frame source,
  16,384 positions per rate at `(i * q + 0.375) % 65540 - 2`.
  Rates shown rounded above were 0.91875, 48000/44100, 2, 3.7 and 8.
  Both output words matched at every tested position.

A Linux x86-64 WSL repeat on Rust 1.99.1 passed the same comparisons.
It showed a similar planar gain and reader slowdown, but little benefit
for stereo or four-channel loudness. Linux load was unrecorded. These
experiments do not qualify ARM, a full processor or any public API.

Before adopting a parallel section, confirm actual channel counts and
measure the complete chain including coefficient swaps, gain, partial
groups and automation. Compare delay words at each block boundary,
exercise exceptional lanes and reset, and run the [numerical checks](../architecture/numerics.md)
on each target. Keep the [scalar measurements](dsp-qualification.md)
as a separate baseline.

## Windows and Linux follow-up

The initial timing differences did not predict numerical differences.
On one Ryzen 9 5900X, a private comparison wrote 3,858,008 bytes per run
as little-endian 64-bit words, zero-extending f32 bit patterns. All ten
files matched byte for byte. SHA-256 for this trace was
`0aab7704f94ecb530e2fa49cde53373321b7d01826366c4ad640afe53377d8c9`.
This identifies the observation, not a portable reference fixture.

The matrix used Windows x86_64-pc-windows-msvc and WSL
x86_64-unknown-linux-gnu, Rust 1.90.0 and 1.99.1, debug and release,
default features. Two more release runs used Rust 1.99.1 with
`-C target-feature=+avx2,+fma` on each OS. Enabling these features
does not request fused arithmetic or prove that each instruction was used.

- **Biquad** compared the library and the four-channel trial over 512
  blocks of 1, 2, 3, 17, 32, 63, 128 and 511 samples, starting at an
  offset of one. Checked every output and both delay words after each
  block with coefficient changes, resets, extreme values, signed zero,
  subnormals, nonfinite inputs and threshold crossings.
- **Loudness** compared the public results and inspected snapshots of
  instrumented baseline and candidate accumulators. Checked f64 sums,
  recent windows, occupied histogram bins, counters and optional reading
  bits around boundaries and reset at 1,005, 44,100 and 48,000 Hz across
  1, 2, 3, 4, 6, 8, 16 and 64 channels. Snapshots were sampled, not taken
  at every frame.
- **Reader** compared all coefficients and deltas and both output words
  at 4,096 positions per rate, `i * 1.03125 - 16`, for the five rates
  above plus 1 and 32. Input was finite, including signed zero and
  subnormals, with zero extension at both ends.

### Why the loudness recommendation remains conditional

An isolated loop repeated 4,096 finite frames 512 times per batch and
read the meter outside the timed region. Each implementation received
the same frames. After warm-up, 11 batches alternated which ran first.
Rust 1.99.1 release assembly on both targets showed scalar widening and
squaring in the baseline and packed operations for multiple channels
in the candidate. Mono stayed scalar. Results below are ns per frame
on the Windows 5600X with 4% and 12% load samples. The last two columns
give paired medians on the same 5900X under higher load (54%, 63%, 51%
before Windows, between runs and after WSL).

| Channels | 5600X baseline min / median / MAD | 5600X candidate min / median / MAD | 5900X Windows | 5900X WSL |
| --- | --- | --- | --- | --- |
| 1 | 0.656 / 0.658 / 0.001 | 0.657 / 0.658 / 0.000 | 0.680 → 0.667 | 0.616 → 0.620 |
| 2 | 0.881 / 0.886 / 0.002 | 0.661 / 0.666 / 0.001 | 0.911 → 0.740 | 0.860 → 0.620 |
| 4 | 1.756 / 1.762 / 0.002 | 0.882 / 0.884 / 0.001 | 1.958 → 1.135 | 1.713 → 0.820 |
| 6 | 2.611 / 2.618 / 0.006 | 1.878 / 1.880 / 0.002 | 2.780 → 2.006 | 2.568 → 1.765 |
| 8 | 3.491 / 3.494 / 0.002 | 1.615 / 1.618 / 0.004 | 4.273 → 2.029 | 3.336 → 1.555 |

The Windows mono regression did not repeat in isolation. Changing loop
structure on WSL changed the measured cost even for the same frame count.
The exact cause is unresolved. No result here warrants a separate Windows
math implementation. Before adopting a change, make shared input traces
and first-difference reporting runnable in CI, include native ARM64 and
measure the real consumer's block sizes and reading cadence. Cross-target
agreement alone cannot detect a common algorithm error. Retain independent
contract tests and the existing portable math policy.
