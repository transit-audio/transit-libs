# Encoded frames to planar binary32

Research only. [Decision](../docs/adr/0003-planar-study.md).
Use the [probe](planar.rs) from the workspace root with
`python tools/planar_trial.py x86_64` on Linux x64. Substitute
`aarch64` on Linux ARM64, `arm64` on macOS ARM64 or `amd64` on Windows x64.

Each column measures nanoseconds per channel sample for a resident
65,536-frame stereo refill. Ranges span the medians of the
[Windows and Linux trials](https://github.com/transit-audio/transit-libs/actions/runs/52293864620)
with Rust 1.90, 1.99.1 and 1.101. Three processes each rotate the
applicable paths for three warmups and 18 timed passes. Use the median
of the three process medians. Optimized builds have overflow checks on.
Hosted CPUs were unpinned. Logs give minimum, quartiles, median and
where available host load.

| Input | Direct | Via sample array | AIFF read and convert |
| --- | ---: | ---: | ---: |
| i16be | 0.720 to 1.621 | 1.216 to 2.398 | 4.757 to 8.901 |
| i16le | 0.662 to 1.443 | 1.104 to 2.356 | 4.941 to 9.001 |
| i24be | 0.863 to 1.728 | 1.343 to 2.587 | 1.357 to 2.612 |
| i24le | 0.849 to 1.871 | 1.302 to 2.839 | 5.387 to 9.323 |
| i32be | 0.962 to 1.587 | 1.357 to 2.780 | 4.929 to 9.314 |
| i32le | 0.624 to 1.621 | 1.120 to 2.776 | 5.301 to 10.114 |
| f32be | 0.604 to 1.235 | 1.179 to 2.619 | 1.142 to 2.522 |
| f32le | 0.712 to 1.300 | 1.122 to 2.496 | n/a |
| f64be | 0.725 to 1.583 | 1.128 to 2.657 | 5.427 to 9.563 |
| f64le | 0.603 to 1.297 | 1.097 to 2.762 | n/a |

Direct conversion assumes complete validated frames. The middle
column materializes exact interleaved sample words and revisits them.
The last includes reader creation, accounting and reading at the first
frame, using AIFF-C sowt for little-endian integers. Little-endian
float is outside that reader. All paths reuse storage and exclude
inspection, disk access, scheduling, ring copies and the audio callback.

The direct path removes the temporary word buffer. It improves every
stereo case in this table against the middle path within each host and
compiler pair. Wider layouts need separate treatment. At 64 channels
and 4,096 frames on Linux x64 with Rust 1.99.1, the median intermediate
to direct ratio across formats was 0.96. The test probes representable
finite float conversions and deterministic signed data. It does not
qualify arbitrary NaNs, clipping, channel remapping, padded PCM or a
public interface. Measure validation and frame delivery together with
conversion before drawing adoption conclusions.

## WAVE cursor trial

Run `python tools/planar_trial.py amd64 refill` with the same architecture
substitutions as above. The [refill probe](refill.rs) reuses the synthetic
fixture builder and the resident trial's deterministic samples. It tests
stereo signed 16, 24 and 32-bit PCM and binary32 and binary64 float.
Every split falls one byte into the frame halfway through the refill.

The five paths in order are conversion only, a prepared selection with
one window, a prepared selection with two windows, and both window shapes
with fresh inspection and selection each time. Cursor paths create a
cursor, check layout, account for the request and convert directly into
the two output planes. The two-window paths consume one staged frame.
The timer excludes storage access, allocation and fixture construction.
Inspection uses a known length and requests only the fields it needs.

Three processes rotate path order over five warmups and twenty measured
passes. Each pass converts 65,536 frames in equal-sized refills and checks
the final output against independent expected bits. Columns after the
path are minimum, lower quartile, median, upper quartile and p95 in
nanoseconds per channel sample. Treat the percentiles as summaries of
pass averages. They do not estimate individual callback tail latency.

### Preliminary measurements at 78ea9a2

[Windows x64, Linux x64 and Linux ARM64](https://github.com/transit-audio/transit-libs/actions/runs/52302130133)
passed on Rust 1.90, 1.99.1 and 1.101. Each cell below gives the
slowest of nine host/compiler medians at 65,536 stereo frames, in ns
per channel sample. Each job combines three process medians by median.
These are unpinned hosted runs. macOS qualification remains open.

| Input | Prepared | Prepared split | Inspect | Inspect split |
| --- | ---: | ---: | ---: | ---: |
| Signed 16 | 0.2062 | 0.2480 | 0.2237 | 0.2608 |
| Signed 24 | 0.8586 | 0.8597 | 0.8766 | 0.8749 |
| Signed 32 | 0.2169 | 0.2542 | 0.2315 | 0.2672 |
| Float 32 | 0.2170 | 0.2609 | 0.2334 | 0.2752 |
| Float 64 | 0.3616 | 0.3748 | 0.3867 | 0.3961 |

All tested large refills met the 2.8 target. At 64 frames, fresh
inspection reached 19.6499 ns per sample. With an existing selection
the slowest median across both delivery shapes was 2.2991. Reuse a
validated selection while its source revision is unchanged. The file
has only format, optional fact and audio chunks. Larger metadata sets
can increase inspection cost. This experiment uses a dedicated stereo
loop. It makes no claim about the generic channel loop, storage latency
or any AIFF path.
