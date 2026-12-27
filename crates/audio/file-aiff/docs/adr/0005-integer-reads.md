# 0005 · Isolate signed 16-bit and 32-bit contiguous reads

Held for performance. [0002](0002-contiguous.md) remains in force.
This branch preserves the isolated fallback trial for review. All
tested approaches showed costs in neighboring formats or short reads.
The 16-bit and 32-bit improvements alone do not qualify the change.

## Trial

Read full-width signed
16-bit and 32-bit words in either byte order through the existing bounded
contiguous helper. This includes AIFF-C `in32`. Leave the 24-bit and
binary32 cases intact. Padded words still need the original validation.
Keep the incremental loop in a private out-of-line method. Skip that
call when the output is full. Keep truncation detection in the caller
after both paths. No new allocation, dependency, ISA requirement, public
type, writer change or migration.

## Why isolate the loop

[Separate and combined trials](https://github.com/transit-audio/transit-libs/actions/runs/52172302296)
showed a regression even when adding just one width. On Linux ARM64
with Rust 1.90 the combined change cost 13.2% across the unchanged
12-bit and 20-bit reads. The result is sensitive to generated code.
The cause within the compiler is unknown. The extra method boundary
limits this interaction and adds a call for incremental reads.

[With the loop isolated](https://github.com/transit-audio/transit-libs/actions/runs/52172575895),
each pass reads 262,144 frames in 4,096-frame windows from memory.
Each of five rotated orders uses one warmup and 15 measured passes
per case. Take the median of the five medians for each build. Compare
the combined change to the mean of the two unmodified controls.
The table reports median speedups by width and median time changes
for padded words and 24-bit reads across mono, stereo, applicable
identifiers and separate and shared binaries. Negative means faster.
These observations do not establish disk throughput or a deadline.

| Native host | Rust | 16-bit | 32-bit | 12/20-bit | 24-bit |
| --- | --- | ---: | ---: | ---: | ---: |
| Linux ARM64 | 1.90 | 20.0× | 25.7× | +0.8% | −0.3% |
| Linux ARM64 | 1.99.1 | 20.5× | 23.9× | −0.4% | −2.9% |
| Linux ARM64 | 1.101 | 21.9× | 25.5× | +0.4% | −0.5% |
| Linux x64 | 1.90 | 20.2× | 21.2× | −1.2% | +2.4% |
| Linux x64 | 1.99.1 | 18.6× | 18.6× | −1.7% | −2.6% |
| Linux x64 | 1.101 | 18.0× | 18.5× | −2.7% | −0.3% |
| Windows x64 | 1.90 | 16.7× | 19.3× | −1.8% | +0.4% |
| Windows x64 | 1.99.1 | 20.6× | 21.0× | −5.2% | +1.2% |
| Windows x64 | 1.101 | 20.3× | 20.4× | −4.2% | −1.4% |

## Neighbor checks

On Linux x64 with Rust 1.90 the original 24-bit loop in the separate
binary rose from 0.602 to 0.634 ns/sample for stereo `in24`. The shared
binary32 stereo case rose from 0.430 to 0.474 ns/sample. The differences
disappeared in a [second layout](https://github.com/transit-audio/transit-libs/actions/runs/52172825979)
but [fixed-affinity repeats](https://github.com/transit-audio/transit-libs/actions/runs/52173125696)
reproduced both on an EPYC 7763. Either new width alone avoided those
two slowdowns on that host. The two existing loops were unchanged in
source. [Short reads](https://github.com/transit-audio/transit-libs/actions/runs/52173445475)
also show the cost of moving the incremental loop. On ARM64 with
Rust 1.99.1 a one-frame read of 8-bit PCM cost about 8% more, while
the 64-frame result was close to baseline.

[Isolating the new integer match too](https://github.com/transit-audio/transit-libs/actions/runs/52173755398)
kept 4,096-frame ARM64 24-bit reads within 1% at the group median.
On Rust 1.99.1, however, the stereo 8-bit single-frame case rose from
11.49 to 12.43 ns/sample in the separate executable and 11.55 to
12.45 in the shared one. [Leaving the incremental loop in place](https://github.com/transit-audio/transit-libs/actions/runs/52174032815)
instead restored the ARM64 1.90 padded-word regression at 4,096 frames
(+20%). The single-width controls showed it too. Keeping the code of
each existing loop intact does not keep its cost constant.

[Specializing at the reader entry](https://github.com/transit-audio/transit-libs/actions/runs/52174351968)
preserved the original loop in the non-target specialization. It added
7,008–10,424 bytes to the Linux probe text size, measured with GNU
`size`. On Linux x64 with Rust 1.99.1, padded reads at 4,096 frames
cost 5.7% more. The separate stereo 12-bit result was 8.386 ns/sample
against 8.010 and 7.989, and the shared result 8.471 against 7.458 and
7.680. ARM64 1.90 was within 1% across the padded group. ARM64 1.101
showed 6.3% higher time with substantial disagreement between duplicate
controls. No uniform penalty is inferred.

## Vectorization check

A local compiler-feature probe compared two default builds with AVX2
enabled on the library alone. On a Ryzen 9 5900X with Rust 1.99.1,
stereo 16-bit big-endian reads went from 0.310 and 0.313 to 0.281
ns/sample, little-endian from 0.304 and 0.304 to 0.329, and `in32`
from 0.318 and 0.318 to 0.333. Six permutations of 15-pass medians,
one logical CPU, 61–63% host load at the endpoints. This compares
builds, without attributing the difference to specific instructions.
The mixed result does not justify explicit SIMD.

## Scope of evidence

The implementation author used their own reader. A separate test author
supplied signed-word cases covering both byte orders, every input split,
destination capacities, scratch, progress and work and inspection limits.
Both continued under the input restrictions of [0001](0001-contract.md).
Logged file operations were reconciled with the allowed files. Isolation
was instructed and audited without an OS sandbox. Dispatch text was
retained separately because the recipient envelopes are encrypted.

The isolated fallback trial passed the 38 pins in every Linux x64,
Linux ARM64 and Windows x64 cell, including both single-width builds.
The temporary measurement harness is available at
[4aaf203](https://github.com/transit-audio/transit-libs/tree/4aaf203e4fb26070d67be3e3ed1647318a3f6150/tools).
Run `python tools/aiff-native.py` there with the respective Rust toolchain
and rustfmt. The individual passes measure memory-backed reads only.
The harness reports minima, quartiles and medians, and Unix load averages
where available. Hosted runs are unpinned unless indicated. A generator
error in the first separate-match trial caused recursion in a test build.
Those results were discarded. The corrected generator inserts a single
call and asserts the count before the independent tests run.

No macOS qualification, approval for adoption or change to the current
reader follows from these results. Revisit if a different strategy
protects both sustained and single-frame cases, or if a consumer can
justify a specific measured tradeoff.
