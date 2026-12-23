# 0001 · Fractional audio reads

The [original reader](https://github.com/transit-audio/transit/tree/bb7ccf56619dc34f5ad1c6dfa6c91591b1712aed/crates/resample)
serves both disk and streaming consumers. Host-owned storage avoids a first-use
lock, heap allocation and a process-wide cache. Replace shared construction
with a call to `SincTable::prepare` before rendering. Preserve both arrays
until all readers finish. Hosts provide any synchronization.

Use 16 zero crossings per side and 512 phases. Evaluate the Kaiser-windowed
sinc in f64 with 60 terms for I0, round once to f32 and set integer zeros
explicitly. Interpolate from f32 forward differences. Accumulate f32 products
in ascending frame order without fusion. Above unity rate widen the kernel
by the rate and scale the sum once by the reciprocal rounded to f32.

The [acceptance test](../../tests/acceptance.rs) measures the analytic
response and the f32 reader on the [sweep](../../tests/sweep/mod.rs).
These maxima apply to the measured grids and refined points.

| Source frames per output frame | Passband error | Alias amplitude |
| --- | --- | --- |
| Below 1 | −73 dB | No alias band measured |
| Above 1 and below 1.5 | −73 dB | −73.5 dB |
| 1.5 through 32 | −78 dB | −78 dB |

At unity and integral positions use `direct` for an exact index.
Check convergence with `cargo run --release --example acceptance`.
The [bit tests](../../tests/pins.rs) use FNV-1a on the little-endian f32
values followed by deltas. To reproduce the pins, use the source revision
above with its math import aliased to transit-math-portable 0.1.0. Run the
same deterministic inputs through the original shared table and print each
output's bits and the table hash in both profiles. Investigate any mismatch
before changing expected values. Reopen for storage, rate, arithmetic,
dispatch or accuracy changes.

[0006](0006-window-preparation.md) qualifies skipping unchanged additions in the kernel.

[0007](0007-acceptance-sweep.md) records the test-only rotation storage.
