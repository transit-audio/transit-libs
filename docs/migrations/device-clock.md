# Device clock measurement · 2026-12-21

[ADR 0020](../adr/0020-device-clock.md) separates clock measurement from
recording placement. This record covers the first implementation,
[`28cc904`](https://github.com/transit-audio/transit-libs/commit/28cc9049ef9a1e76ad56166cc6ed330d23b31ac6).
It does not qualify an application switch.

## Independent checks

Run `cargo test --locked -p transit-time-device-clock` in debug and
release. The [package tests](../../crates/time/device-clock/tests/pins.rs)
use an integer oracle at 128 kHz. One frame is exactly 15,625 half-ns.
They compare every ordinal from 0 through 32,000 relative to a large
origin for capture and presentation, then check the inverse. Separate
cases cover local half ties, invalidation, drift, discontinuities,
step recovery, repeated ticks and missing uncertainty.

The [native comparison](https://github.com/transit-audio/transit-libs/actions/runs/50879031216)
passed on Windows and Linux x86-64 and macOS and Linux ARM64 with Rust
1.90.0 and 1.100.1. Its [clock observations](../../tools/verification/README.md#device-clock)
check residual, offset, period, coverage and projections in baseline
and feature builds. The clock has no runtime SIMD dispatch.

## Stream compatibility

Use the [external replay checker](../../tools/device-clock-replay/README.md)
with the synthetic pairs from `crates/playback/tests/device_clock_replay`
at Transit `6de81baf66a5a24a260947d1fce106428068fac6`. This provisional
dataset freezes behavior at `e55aa592`. Keep the trace and its expected
file together. Run the checker again on the reviewed fixture revision.

All 28 pairs matched on Windows x86-64 MSVC (1.90.0 and 1.99.1) and
Linux x86-64 GNU under WSL2 (1.99.1) in release mode. The comparison
covered 8,703 fit updates, 7,804 maps including binary64 bits, 2,407
reads and 3,200 conversion records including missing maps and failures.
The native ARM64 suite used the independent package and shared fixtures.
It did not run these external pairs. Pin order, worker settlement,
fallback, calibration, take labels and placement remain application gates.

### Arithmetic guard correction

The expanded provisional set at Transit
`9cda423a2c0acc63b35fd133372670324a56496b` exposed a false match.
At `9e5dd1c` all 42 cases matched because an out-of-range fit could
restart as warmup. [Decision 0002](../../crates/time/device-clock/docs/adr/0002-arithmetic.md)
keeps arithmetic rejection visible.

The strict checker must now fail on the unadapted legacy pair
`replay871_fit_arithmetic_guard` at event 84, stream b, observation 82.
The 21 fits from 84 through 120, 126 through 158 and 168 through 172
(step four within each group) report arithmetic failure with no map.
Read 162 reports 19 rejected fits and zero discontinuities in place of
zero and two. The other 41 pairs remain exact. Accept this declared
[recovery difference](../../crates/time/device-clock/README.md#recovery-after-a-rejected-fit).
The application must preserve the cause, apply existing wait, fallback
and uncertainty rules during recovery and leave committed placements
unchanged. Verify those behaviors through the adapter before adoption.

Three independent regressions fail on `9e5dd1c`. A consistent 60 ms
tail masks the range error as warmup. A 150 ms tail after a large gap
can immediately publish a map. A validity deadline overflowing by one
callback preserves the error but changes the break count and history.
Checking the error label alone misses the last case. Check the retained
window, counters, map availability and next revision as well.

## Cost

Subtract timestamps and ordinals in i128. After checking the absolute
difference against 2^40, convert through i64. That integer fits exactly
in both i64 and binary64. To reproduce the comparison, build a second
copy with only `delta as i64 as f64` changed to `delta as f64` inside
`validated_delta`. Run the [standalone probe](../../tools/verification/clock.rs)
against each optimized library. Both passed the nine public regression
tests. Neither path changes the order of floating operations.

Windows x86-64 MSVC, Ryzen 5 5600X, Rust 1.99.1, `rustc -O`, default
features. CPU busy was 2.1% before and 8.9–26.3% during the runs.
Each cell gives minimum / median / MAD in ns across six process medians,
alternating order. Each process measured 21 batches after warm-up.

| Operation | Direct i128 conversion | Via checked i64 |
| --- | ---: | ---: |
| Frame to host | 10.42 / 10.61 / 0.13 | 10.34 / 10.64 / 0.17 |
| Host to frame | 16.09 / 16.29 / 0.15 | 10.84 / 11.07 / 0.15 |
| Rolling fit | 4,797.07 / 4,799.61 / 2.10 | 678.52 / 680.38 / 1.86 |
| Step and refit | 5,421.88 / 5,423.44 / 0.78 | 806.25 / 807.81 / 1.56 |

On that build the estimator occupied 5,856 bytes, a snapshot 144 and
a reading 184. These are value sizes. The positive control detected a
heap allocation and free. Construction, updates, recovery and reads
showed zero allocations, reallocations and frees. Timing excludes
publication, queues and transport and cannot guarantee a deadline.
