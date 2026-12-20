# SIMD feasibility · 2026-12-20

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
