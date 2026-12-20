# Channel processing qualification · 2026-12-20

The [planar operation](../../crates/audio/biquad/docs/adr/0002-planar.md)
uses independent filter states. The [meter change](../../crates/audio/loudness/docs/adr/0002-channel-energy.md)
uses the existing API. Both are safe Rust with default features. No new
dependency, target requirement, runtime ISA selection or change to the
rounding contract. The compiler chooses instructions for each target.

## Initial native comparisons at `efc49d5`

Run [the benchmark](../../tools/verification/README.md) with
`python tools/verification/measure.py`. The biquad baseline calls
`process_block` separately per channel. The meter baseline is from
`c93cac5`. The benchmark times the public APIs, including shape checks,
filter-state setup and writeback. Four-channel active data uses
`((i + 17 * channel) * 73 % 257) / 128.0 - 1`. Threshold noise spans
±6e−25. The meter accepts 48 kHz K-weighted input and uses unit weights.
These timings exclude K weighting, coefficient design and the caller's
audio graph. Do not infer a host callback budget.

The Ryzen 5 5600X ran x86-64 MSVC on Windows 11 Home and GNU Linux under
WSL. Values are ns per channel-sample for filtering and ns per input
frame for loudness. One warm-up and nine alternating paired measurements
of 131,072 frames used release defaults. The first table gives minimum /
median / median absolute deviation for Rust 1.100.0 on Windows. CPU load
sampled at 2% and 6% before and after the run.

| Workload | Baseline | Candidate |
| --- | --- | --- |
| Filter, active, 4 ch, 32 frames | 2.605 / 2.610 / 0.004 | 1.118 / 1.121 / 0.003 |
| Filter, silent, 4 ch, 32 frames | 1.765 / 1.772 / 0.005 | 1.121 / 1.122 / 0.001 |
| Filter, threshold, 4 ch, 32 frames | 9.355 / 9.368 / 0.010 | 1.121 / 1.122 / 0.001 |
| Filter, active, 2 ch, 32 frames | 2.555 / 2.615 / 0.003 | 2.546 / 2.559 / 0.013 |
| Filter, active, 4 ch, 512 frames | 2.630 / 2.634 / 0.003 | 0.997 / 0.997 / 0.001 |
| Filter, silent, 4 ch, 512 frames | 1.533 / 1.533 / 0.000 | 1.001 / 1.001 / 0.000 |
| Filter, threshold, 4 ch, 512 frames | 9.146 / 9.191 / 0.010 | 0.996 / 0.997 / 0.001 |
| Filter, active, 2 ch, 512 frames | 2.631 / 2.633 / 0.002 | 2.630 / 2.631 / 0.001 |
| Meter, 1 ch | 0.657 / 0.658 / 0.000 | 0.657 / 0.658 / 0.001 |
| Meter, 2 ch | 0.911 / 0.912 / 0.001 | 0.663 / 0.665 / 0.000 |
| Meter, 4 ch | 1.752 / 1.752 / 0.001 | 0.888 / 0.890 / 0.001 |
| Meter, 6 ch | 2.620 / 2.621 / 0.002 | 2.150 / 2.152 / 0.001 |
| Meter, 8 ch | 3.493 / 3.497 / 0.003 | 1.769 / 1.773 / 0.001 |

Other compiler and host pairs below show baseline → candidate medians.
The column headings include CPU load samples before and after each run.

| Workload | Windows 1.90.0 (5%, 2%) | Windows 1.99.1 (2%, 1%) | WSL 1.90.0 (21%, 26%) | WSL 1.99.1 (10%, 16%) |
| --- | --- | --- | --- | --- |
| Filter, active, 4 ch, 32 frames | 3.956 → 1.157 | 2.609 → 1.117 | 3.909 → 1.156 | 2.487 → 1.062 |
| Filter, silent, 4 ch, 32 frames | 1.803 → 1.158 | 1.765 → 1.121 | 1.620 → 1.110 | 1.661 → 1.066 |
| Filter, threshold, 4 ch, 32 frames | 10.110 → 1.165 | 9.363 → 1.122 | 9.800 → 1.179 | 8.976 → 1.061 |
| Filter, active, 2 ch, 32 frames | 3.840 → 3.847 | 2.615 → 2.555 | 3.818 → 3.773 | 2.446 → 2.428 |
| Filter, active, 4 ch, 512 frames | 4.148 → 1.041 | 2.636 → 0.996 | 4.067 → 1.016 | 2.509 → 0.939 |
| Filter, silent, 4 ch, 512 frames | 1.544 → 1.041 | 1.538 → 0.999 | 1.533 → 1.033 | 1.464 → 0.949 |
| Filter, threshold, 4 ch, 512 frames | 9.957 → 1.041 | 9.185 → 0.995 | 9.769 → 1.070 | 8.801 → 0.949 |
| Filter, active, 2 ch, 512 frames | 4.147 → 4.135 | 2.632 → 2.631 | 4.251 → 4.158 | 2.504 → 2.503 |
| Meter, 1 ch | 0.658 → 0.659 | 0.658 → 0.657 | 0.663 → 0.653 | 0.620 → 0.620 |
| Meter, 2 ch | 1.092 → 0.667 | 0.911 → 0.670 | 1.081 → 0.660 | 0.828 → 0.623 |
| Meter, 4 ch | 1.767 → 0.885 | 1.749 → 0.884 | 1.766 → 0.887 | 1.662 → 0.940 |
| Meter, 6 ch | 2.620 → 1.492 | 2.617 → 2.148 | 2.682 → 1.565 | 2.479 → 2.045 |
| Meter, 8 ch | 3.516 → 1.643 | 3.493 → 1.770 | 3.521 → 1.829 | 3.498 → 1.743 |

## What changed during qualification

- For four active channels at 32 frames, the Windows 1.100.0 median fell
  from 2.610 to 1.121 ns. Keeping setup outside the inner loop also
  enabled packed arithmetic on 1.90.0. Fewer than four channels use
  scalar filtering. A small validation cost is possible for short blocks.
- Masking nonfinite inputs in every layout regressed mono on Windows
  1.90.0 (0.659 to 0.874 ns). Retain the skip for mono. The initial
  six-channel WSL 1.90.0 candidate took 2.831 ns against 2.626 ns.
  Inlining the frame update improved this case without changing the
  arithmetic. Inspect other compilers and workloads before assuming a gain.
- A Windows release allocation probe with six channels, 7,500 blocks of
  32 frames and periodic loudness reads observed zero allocations,
  reallocations and frees using external instrumentation (stats_alloc
  0.1.10). The libraries require caller-owned buffers.
- On Windows 1.100.0, matching the emitted loops to the measured executable
  and single-stepping with LLDB confirmed a packed f32 multiply in the
  planar loop and a packed f64 add in the four-channel meter. Timing runs
  were separate from debugger runs. CI checks generated instructions and
  runs the measured functions, while the independent AVX2/NEON assembly
  test verifies its own results. Compiler output can vary by target.

Check the shared [observations](../../tools/verification/observations.txt)
and compare each output and both state words across scalar, planar and
test-only instruction paths. Package tests also cover different coefficients
per channel, remainders, uneven lengths, reset, overflow, invalid samples
and individual meter sums. Remeasure with real layouts and automation
before migration. No application or release changes are part of this work.

## Silent-block follow-up

The [first native CI run](https://github.com/transit-audio/transit-libs/actions/runs/50644917629)
showed a regression on macOS ARM64 with Rust 1.100.1. For silent 32-frame
blocks the four-channel median rose from 1.494 to 1.946 ns per channel-sample.
Active audio was faster. On Linux x86-64 the hosted six-channel meter also
varied from the local result (2.055 to 2.340 ns). Shared runner load was
unknown. Check the intended processor and toolchain before claiming a speedup.

The follow-up skips groups with cleared delays and exclusively positive
zero input. A regression test covers negative zero, a late impulse and
a two-frame filter tail crossing into a silent block. No samples can be
skipped on the basis of an amplitude threshold. The same four-channel
benchmark on the 5600X gave these independent repeats. Cells are minimum /
median / MAD in ns per channel-sample. Load was sampled at both ends.

| Host and compiler | Load | Input | Frames | Scalar | Planar |
| --- | --- | --- | --- | --- | --- |
| Windows 1.90.0 | 7%, 2% | active | 32 | 3.953 / 3.956 / 0.002 | 1.153 / 1.160 / 0.005 |
| Windows 1.90.0 | 7%, 2% | silent | 32 | 1.798 / 1.807 / 0.004 | 0.372 / 0.396 / 0.014 |
| Windows 1.90.0 | 7%, 2% | active | 512 | 4.146 / 4.150 / 0.004 | 1.040 / 1.040 / 0.000 |
| Windows 1.90.0 | 7%, 2% | silent | 512 | 1.536 / 1.538 / 0.002 | 0.233 / 0.233 / 0.000 |
| Windows 1.100.0 | 1%, 3% | active | 32 | 2.598 / 2.608 / 0.001 | 1.122 / 1.124 / 0.001 |
| Windows 1.100.0 | 1%, 3% | silent | 32 | 1.764 / 1.768 / 0.003 | 0.289 / 0.290 / 0.000 |
| Windows 1.100.0 | 1%, 3% | active | 512 | 2.628 / 2.634 / 0.006 | 0.997 / 0.998 / 0.001 |
| Windows 1.100.0 | 1%, 3% | silent | 512 | 1.532 / 1.538 / 0.003 | 0.231 / 0.231 / 0.000 |
| WSL 1.90.0 | 6%, 6% | active | 32 | 4.337 / 4.644 / 0.200 | 1.218 / 1.404 / 0.058 |
| WSL 1.90.0 | 6%, 6% | silent | 32 | 2.129 / 3.559 / 0.089 | 0.497 / 0.814 / 0.073 |
| WSL 1.90.0 | 6%, 6% | active | 512 | 4.438 / 4.557 / 0.029 | 1.225 / 1.234 / 0.005 |
| WSL 1.90.0 | 6%, 6% | silent | 512 | 1.568 / 1.652 / 0.084 | 0.286 / 0.314 / 0.028 |
| WSL 1.99.1 | 11%, 11% | active | 32 | 2.590 / 2.644 / 0.050 | 1.113 / 1.134 / 0.013 |
| WSL 1.99.1 | 11%, 11% | silent | 32 | 1.753 / 1.766 / 0.013 | 0.332 / 0.332 / 0.000 |
| WSL 1.99.1 | 11%, 11% | active | 512 | 2.633 / 2.646 / 0.012 | 0.994 / 1.008 / 0.014 |
| WSL 1.99.1 | 11%, 11% | silent | 512 | 1.530 / 1.542 / 0.008 | 0.284 / 0.284 / 0.000 |
