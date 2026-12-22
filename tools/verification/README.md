# Native DSP verification

From the root, run `python tools/verification/run.py` with Python 3.10+
and Rust 1.90 or later. Use `--expect aarch64` or `--expect x86_64`
to require a particular native runner. The [CI matrix](../../.github/workflows/native-dsp.yml)
runs on Windows and Linux x86-64 and macOS and Linux ARM64, with stable
and minimum Rust. Use native hardware. The host checks reject a mismatched
compiler target and Rosetta. They cannot identify every possible emulator.

## What a pass establishes

For each debug and release pair, the runner builds the seven locked packages
as ordinary libraries in temporary directories. A standalone Rust consumer
compares 310 ordered observations with [one fixture](observations.txt).
The second build also compares directly with the first. No package contains
this tool. It adds no Cargo dependency or production dispatch.

- The baseline uses default target settings and the public API.
- x86-64 requires AVX2 and FMA availability. The second build enables both.
  The explicit biquad probe uses 256-bit arithmetic and an AVX2 integer
  shift. It deliberately uses separate multiply and add instructions.
  No fused execution is claimed.
- AArch64 has baseline NEON. The second build explicitly computes two
  four-lane groups using NEON. This compares algorithms on the same ISA.
- The [test-only assembly](packed.rs) computes output and both next delays
  for each lane. It also shifts the output bits to remove the sign. The
  recovery test consumes that result and compares it with the scalar shift.
  The probe checks all 128 lane results and states against the public
  filter. It also exercises tail widths one through seven with zero
  padding, a four-byte input offset and checks on inactive lanes.
  It reports completed frame and tail counts. Missing or partial
  execution fails. The consumer also checks the production planar method
  against the same scalar outputs and delay words.
- These checks exercise the [numerical contract](../../docs/architecture/numerics.md)
  alongside independent package tests. The [decision](../../docs/adr/0011-execution-checks.md)
  explains the scope. This is neither a speed test nor a release approval.

## Measuring production paths

The `sinc/setup` rows compare the original table at 66c0881 with the
checkout. Each batch prepares five tables in reused storage. After
warm-up, nine alternating pairs report minimum, median and MAD in
ns/table and the within-pair ratio. The probe compares all value and
delta bits outside timing. Use a full clone with both revisions.

Run `python tools/verification/measure.py` in a clone containing commit
`c93cac5`. A standalone optimized consumer compares the new meter with
that revision’s source compiled against the same portable math library.
The planar comparison uses the current independent scalar filters on
the same inputs. Both paths run and their results must agree. The runner
also checks the assembly of the measured four-channel loops for packed
arithmetic. Compiler changes may require reviewing symbol or instruction
spelling. This check reports code generation, separate from the explicit
instruction probe above. Timings are observations, never pass criteria.

The report gives minimum, median and median absolute deviation over nine
alternating paired batches of 131,072 frames after warm-up. It includes
per-block setup and state writeback. The timer excludes buffer restoration
and meter initialization. Both meters start with populated histograms.
The push measurement excludes readings. The 128- and 512-frame workloads
read and store integrated loudness once per block. After each pair the
runner checks the gate count and every stored reading, including its bits.
The new/base row summarizes ratios computed within pairs. Values below
one favor the new path. Windows and Linux report system CPU usage over
the process lifetime, including the benchmark. Record hardware and host
load separately on virtual machines. Shared CI runners are noisy.

## Diagnosing a mismatch

Read the first record, operation, frame or checkpoint, lane and field.
Finite f32 values, infinities and both zeros use eight hexadecimal digits.
NaNs use one class. A packed assertion shows input and both values.
For loudness the first observed mismatch can follow the causal sample.
Replay [the generator](main.rs) up to that checkpoint and narrow the
interval before changing any pin. The runner tests the diagnostics by
changing a zero sign, truncating a trace and omitting execution evidence.

## Provenance and regeneration

The inputs are synthetic. Integer multiplication wraps at 32 bits before
a signed conversion and power-of-two scaling. The special inputs and all
operation sequences live in the generator. Biquad fixtures include swaps,
independent cleanup, zero signs, threshold neighbors, subnormals, overflow,
nonfinite recovery and reset. Smoothing includes rejected retargeting.
Loudness covers six layouts, rounded step lengths and reset. Stereo reads
use seven rates and seven positions including both edges.

The five peak rows use hand-calculated maxima of successive prefixes.
Empty and nonfinite/zero inputs produce positive zero, then the smallest
subnormal, 1.5 and the largest finite magnitude win in turn.

The 12 PCM rows are hand-derived from the [sample contract](../../crates/audio/pcm/docs/adr/0001-contract.md).
Multiply by the full-scale magnitude, truncate, saturate and split into
little-endian bytes. Decode the resulting integer at each width. The last
input is one binary32 step below unity, giving a 32-bit code of 2^31 − 128.

The initial observations came from the Windows x86-64 debug consumer at
library revision `e14907e`, Rust 1.99.1. They capture behavior and cannot
prove the algorithm independently. Run `python tools/verification/review.py`
to check the 128 biquad rows against a Python calculation with explicit
binary32 rounding after each operation. It consumes the pinned input words
and checks output and delay words without calling Rust. The remaining
domains retain their independent package tests. To propose a revision, run
`python tools/verification/run.py --candidate candidate.txt` with an unused
path outside the repository. This compares all builds with the first run,
then writes a new file exclusively. Review its diff against the contract,
independent package fixtures and other native targets. Never select
different expectations per platform. Ordinary CI cannot refresh pins.

Use `python tools/verification/measure.py --placement` for the optional
six-channel x86-64 placement sweep. This requires a layout that covers
all 512 eight-byte offsets modulo 4096. It fails if coverage is incomplete.
See the [placement measurements](../../docs/migrations/loudness-placement.md).

## Grouped FFT experiment

Run `python tools/verification/fft.py --qualify` from the repository root.
Repeat with `--avx2` on supported x86-64 machines. A baseline executable
checks support before the accelerated build runs. Use `--save DIR` with a
new directory for assembly and the executable. Feature flags alone say
nothing about which instructions executed.

The runner restores the single-stage traversal from `66c0881` in a
temporary baseline that shares the current butterfly arithmetic.
It compares that baseline with the paired stages in the workspace.
Use `--grouped` to compare the earlier [grouped butterflies](grouped.rs)
against the same baseline instead. It compares both scalar components
of each complex result by bits and reports the first differing index.
Real inverse outputs use one scalar per sample. Sizes range from 256
through 524,288, with exact, double and quadruple tables where supported.
The optional qualification step runs package release tests in another
temporary workspace for the selected candidate. Production sources stay intact.

Each row shows precision, length, table capacity, operation and three
minimum/median/MAD triples over seven alternating pairs after warm-up.
Times in microseconds cover the baseline and candidate, followed
by the paired candidate/baseline ratio. Complex operations include input
restoration. Real transforms use separate output storage. Allocation,
table preparation and comparison are outside timing. This measures
transform cost only. No application consumer is switched by the study.

## Consecutive reader positions

Run `python tools/verification/positions.py` to compare two mono reads,
the current stereo reader and groups of four output positions, both
outlined and inlined. The synthetic resident planar source has unequal
channel lengths and offsets. Every measured starting position is
checked by bits along with source edges, short groups, odd tails and
a rate switch after seven frames. Each timed call includes mapping,
tap ranges, interpolation, gathers, scaling and stores. The four paths
rotate order over twelve trials after warm-up. Units are ns per stereo
frame, reported as minimum / median / MAD. The harness excludes disk
cache management, loop wrapping, fades and mixing.

Manual native verification runs both experiments. Linux jobs install
missing GNU binutils and GDB from the runner's Ubuntu repositories after
timing. These GPL tools inspect development binaries only. No package
links or distributes them. For a local Linux run with GNU
binutils and GDB, run `python tools/verification/positions.py --save pos`
and `python tools/verification/fft.py --save transform` followed by
`python tools/verification/trace_studies.py pos/positions transform/fft`.
The debugger separately steps the first reached packed multiply in each
identified candidate function. For the reader it looks for four binary32
lanes in the outlined group. An absent instruction or missing debugger
supplies no execution evidence. This diagnostic cannot establish that
every loop, input or compiler uses the same instructions.

## Device clock

The last six observations use a synthetic 48 kHz clock with a 2 ms
output delay. Five callback errors (0, 300, −600, 300, 0 ns) sum to
zero and have zero first moment. The reference period is 62,500/3 ns,
the offset 2,000,000 ns and the maximum residual 600 ns. Round each
exact rational frame time to the nearest ns. The inverses recover
the original ordinals. No device or operating system clock is read.

Run `python tools/verification/clock.py` for a standalone release
measurement. The reader test supplies the locked allocation counter.
Check the counter with a positive control before measuring construction,
updates, reads, rejection and recovery. Report value sizes separately
from stack usage. One warm-up and 21 batches measure 32,768 conversions,
1,024 full-window updates or 64 independent step recoveries per batch.
For recovery the fourth shifted callback spans 120 ms with its three
predecessors, so it can publish after the retry. State preparation is
outside the timer. These observations cannot bound callback latency.
See the [stream replay](../device-clock-replay/README.md) for application
compatibility checks.

## Loudness layout reset

Run `python tools/verification/reset.py` on the native host. This standalone
release probe links the locked allocation counter already built by the
reader's realtime test. A positive control checks the counter. The probe
requires zero allocations, reallocations and deallocations for invalid,
unchanged and changed weights at capacities 1, 16 and 64. The loudness
package and its consumers have no dependency on the counter.

The 16-lane timing alternates stereo and a six-channel layout at 48 kHz.
The six-channel layout excludes LFE.
A populated call follows 24,137 frames, leaving two accepted windows and
137 pending frames. Input preparation is outside the timer. The repeated
case measures 1,024 resets per batch on the same warm storage. Both
report minimum, median and median absolute deviation over 101 trials
after one warm-up. Single-call readings include timer overhead and can
be quantized. These observations exclude host filter resets and give no
worst-case deadline guarantee.

## Fixed-capacity loudness

Run `python tools/verification/measure.py` in a full checkout containing
both the original comparison revision and `272f8611`. Rows named
`cached/capacity/active` use the latter as the baseline. They include
a gate-count check after every 128 frames. Recompute loudness only on
a changed count and compare every cached count and reading bit after
each pair. Zero-pad both samples and weights. Each timed path consumes
131,072 synthetic frames at 48 kHz. Use the same nine alternating pairs
after warm-up as above. These are meter costs, excluding the caller's
filters and callback overhead.

On Windows x86-64 MSVC with Rust 1.99.1 and default features, a Ryzen 5
5600X measured the following ns/frame, minimum / median / MAD. Host CPU
busy was 4.0% before and 9.9% during the run. Two runs agreed on the
direction at every capacity-16 width listed below. In the first run, dense meters with
capacity 1, 2 or 6 had paired median ratios of 1.000, 1.001 and 1.000.

| Capacity 16 | Original | Weighted prefix | Paired ratio |
| ---: | ---: | ---: | ---: |
| 2 active | 7.721 / 7.822 / 0.021 | 3.143 / 3.172 / 0.018 | 0.405 |
| 6 active | 7.755 / 7.800 / 0.024 | 3.619 / 3.667 / 0.011 | 0.467 |
| 16 active | 7.778 / 7.820 / 0.024 | 5.421 / 5.487 / 0.039 | 0.699 |

At full width all lanes still run. The change there comes from a
different loop shape. Check each compiler and actual consumer before
drawing conclusions about end-to-end performance.
