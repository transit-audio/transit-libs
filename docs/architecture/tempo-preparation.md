# Musical time · preparation qualification

**Recommendation for the first implementation.** Use one reduced positive
ratio of frames per tick and one pair of signed integer projections for
a prepared segment. Give positions and displacements distinct meanings.
Prepare exact boundary decisions outside rendering. Keep map publication,
source identity, transport and synchronization in the DAW. No package or
production change is approved by this study.

## Established work and decisions

| Evidence | Consequence for Transit |
| --- | --- |
| [Ardour, Handling Time](https://ardour.org/timing.html) describes a cycle-boundary event that both cycles can exclude. Its [time representation](https://ardour.org/representing-time.html) separates domains, positions, and anchored distances and discusses map snapshots. | Same class as #862. Transit observed different processor tempo at the same frame. It did not demonstrate a lost event. Use half-open blocks and the same comparison and map revision for both queries. Preserve the original coordinate. No need for another global clock unit or an RCU implementation in this library. |
| [Dannenberg, Music Representation, 1989](https://www.cs.cmu.edu/~rbd/papers/Music-Representation-ICMC-1988.pdf#page=1) explicitly discusses denominators exceeding 64 bits. The publication note dates it to 1989 despite the filename. | Bound the rate and prepared decision separately from the accumulated rational. Fixed-width rates alone cannot bound a map prefix to that width. |
| [Dannenberg, Abstract Time Warping, 1994](https://www.cs.cmu.edu/~rbd/papers/Abstract-Warping-ICMC-1994.pdf#page=1) distinguishes transforming event endpoints from warping the signal. [Languages for Computer Music, 2018](https://www.frontiersin.org/journals/digital-humanities/articles/10.3389/fdigh.2018.00026/full) distinguishes logical and execution time. | For a span from t to t+d, take F(t+d) − F(t). For adjacent integer spans subtract identically projected endpoints. Avoid a global duration scale, implicit resampling or a scheduler. |
| [Dannenberg and Bencina, 2005](https://www.cs.cmu.edu/~rbd/doc/icmc2005workshop/real-time-systems-concepts-design-patterns.pdf), especially memory management and event buffers. | Keep preparation, allocation and final reclamation away from the callback. Transfer an immutable ready snapshot. The DAW chooses the handoff mechanism, policy on failure and event priority. |
| [FFmpeg timestamp utilities](https://ffmpeg.org/doxygen/trunk/group__lavu__math.html) expose integer rescaling, directed rounding and nearest with halves away, cross-base comparison, duration-aware rescaling and stable addition. [Rational reduction](https://ffmpeg.org/doxygen/trunk/group__lavu__math__rational.html) reports whether reduction within a size limit stayed exact. | Use one quotient/remainder operation with explicit projections. Compare coordinates before placement. Reject unrepresentable results explicitly. FFmpeg documents INT64_MIN for unrepresentable rescaling and a range precondition for av_compare_ts. Avoid sentinels or approximate reduction here. av_add_stable addresses repeated equal increments. av_rescale_delta carries packet timing state. Neither establishes equality at arbitrary tempo joins. Anchored absolute positions avoid both a second incremental clock and chained rounding. |
| [Shewchuk, adaptive precision and robust predicates, 1997](https://www.cs.cmu.edu/~quake/robust.html) increases arithmetic work only when the sign is uncertain. | Apply the principle to the sign of a timing comparison. The bound below derives from integer division. No dependence on geometric expansion algorithms, floating-point environment or an empirical epsilon. |

These are conceptual sources. The [study](../../tools/tempo-study/probe.rs)
and [reference checks](../../tools/tempo-study/oracle.py) were written
independently from the local equations and DAW observations. No external
implementation, code fragment, table or test vector was imported. The
existing development-only stats_alloc 0.1.10 measures heap requests.
No dependency was added to a production package.

## Source and compatibility contract

With sample rate R and 960 ticks per quarter, decode a positive BPM value
N/D once, then reduce R×D / (16×N) by gcd to get p/q. The decoder is the
only source-specific step. At 48 kHz, 12,000 hundredths, 500,000 µs per
quarter and binary64 120 all yield 25/1.

| Source | Exact BPM | Studied input |
| --- | --- | --- |
| Authored hundredths H | H/100 | 500–100,000 |
| MIDI microseconds per quarter U | 60,000,000/U | 60,000–12,000,000 |
| Computed or legacy binary64 | significand divided by a power of two | finite 5–1000 |

These MIDI bounds reflect the BPM range. Other MIDI values require an
explicit caller decision. Do not clamp them into the studied domain.

**Legacy rule.** Decode untagged BPM through the existing session reader.
Preserve the resulting binary64 bits and existing sample coordinates.
Never infer a decimal or MIDI source, even if formatting and parsing a
hundredth returns those bits. No retiming on open, save or display.
Use exact decoded bits for subsequent conversions under the new contract.
Require explicit, versioned adoption for existing projects, with a way to
identify changed derived boundaries before switching. Preserve tags and
exact values for newly authored or imported sources. Include the source
semantics and numerical contract version in persistent cache identity.
Identical displayed BPM or binary64 bits alone are insufficient. See the
[disagreement counts](musical-time-precision.md#scale-of-the-choice).

At [Transit c9959eae](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/crates/model/src/session.rs#L860-L885)
an isolated Windows probe passed 3,079 tempo values through three
Session::to_json / from_json cycles. All tick positions, BPM bits,
tempo fingerprint and the playhead at 4875 survived. Inputs were 5,
its successor, 120.1, 67.2, 93.4567891234, the predecessor of 1000,
1000 and for i = 0…1023 the binary64 results of 60+i/100,
60,000,000/(470,000+i) and 90+60×(i/1024), spaced 960 ticks apart.
This tests current serialization. It does not establish original author
intent, tagged migration or old-project playback parity.

## Bounds and work

The prototype accepts 8,000–768,000 integral Hz, 1–10,001 strictly
increasing segment starts beginning at tick zero, start ticks through
2^41 and exact start frames through 2^40. Extend the first segment
backwards. Signed queries check both input and exact output within
±2^41 ticks and ±2^40 frames. The count is an experimental resource
limit, not an inferred DAW file limit. Invalid order, source, rate,
count, range or storage reservation returns an error. Discard partial
preparation. Never substitute a saturated boundary. The DAW owns the
existing NaN and saturation adapter for legacy placement.

1. **Preparation filter.** For each duration use integer division to retain
   whole frames and 96 fractional bits. Keep the discarded residual r/q
   in units of 2^−96 frame. The sum is either exact or strictly between
   the lower bound and that bound plus one unit per nonzero remainder.
   At each start multiply by 2q of the incoming rate. With q < 2^53 the
   uncertainty is below 10,001 × 2^54 / 2^96, hence less than one cell.
   The open interval either determines the cell or crosses one threshold.
2. **Exact decision.** In parallel maintain a common denominator below
   2^58 for the accumulated residual. Its numerator stays below 2^72.
   The threshold comparison fits 128 bits. If the denominator would
   reach that limit, stop maintaining it. On demand replay discarded
   remainders from prepared tick starts and rates into a wide fraction.
   Advance only from the previous replay point. No repeated scan from
   zero per decision. Never feed the quantized start into the next sum.
3. **Prepared read.** For C from the [integer projection proof](musical-time-precision.md#keeping-queries-bounded),
   store B = C − 4pT. Forward uses (4pt + B)/(4q), inverse uses
   (4qn − B)/(4p). Floor, ceiling and nearest use Euclidean quotient
   and remainder. Both eligibility predicates preserve equality.
   Select the last start no later than the tick or due frame, including
   coincident frames. The first segment covers negative pre-count.
   Search takes at most 15 comparisons at this cap with the measured
   Rust slice search. Arithmetic count is bounded. No exact replay or
   heap activity occurs in a read. This does not guarantee CPU cycles,
   callback deadlines, or exact fractional output.

The wide accumulator uses two 32-bit limbs per slot. With at most
10,000 additions the denominator is below 2^(53×10,000), and the
numerator needs at most 14 more bits. Reservation is
ceil((53×count+128)/32) slots. Each update and any comparison scans
at most 16,569 slots. A conservative bound is 331,380,000 slot visits
for those passes combined. Usual preparation is linear in segment count.
The wide fallback can be quadratic. Integer products and carries fit
128 bits. Release overflow checks were enabled. The cap is important.

## Measurements

Ryzen 9 5900X, Windows x86-64 MSVC and Linux x86-64 GNU under WSL
on the same machine. Median preparation time in microseconds, including
allocation and destruction. The last column is the median nanoseconds
for a pair of lookups, one in each direction, on Windows 1.99.1.
Each returns all three projections. It includes test index selection.
The [raw results](../../tools/tempo-study/results.csv) give minimum,
median, median absolute deviation, maximum and host load for every run.

| Fixture | Win 1.90 | Win 1.99.1 | WSL 1.90 | WSL 1.99.1 | Pair ns |
| --- | ---: | ---: | ---: | ---: | ---: |
| One tempo | 0.073 | 0.080 | 0.038 | 0.037 | 40 |
| 128 mixed sources | 12.57 | 15.56 | 6.30 | 6.12 | 63 |
| 10,000 binary ramp | 1,523 | 1,445 | 761 | 756 | 112 |
| 10,000 hundredths | 1,132 | 1,028 | 533 | 515 | 113 |
| 10,000 MIDI periods | 1,166 | 1,329 | 625 | 583 | 143 |
| 10,000 alternating | 645 | 635 | 387 | 363 | 111 |
| 10,001 coincident-frame stress | 568 | 567 | 328 | 316 | 108 |
| 10,001 large-origin stress | 658 | 628 | 386 | 365 | 109 |
| 9,999 complementary segments | 127,262 | 110,567 | 103,450 | 98,809 | 117 |

The MIDI sequence had 9,998 uncertain starts. Keeping the small fraction
reduced Windows 1.99.1 median preparation from 105.18 ms to 1.33 ms.
The alternating sequence had 6,665 and fell from 6.99 to 0.64 ms.
The complementary sequence used 4,999 first parts then their complements
with p = 2^27 and odd q from 4,194,305 through 4,204,301. Each pair spans
p frames. Just two uncertain starts triggered 34,368,446 limb updates.
A forced wide replay on the binary ramp cost 224–334 ms median across
builds. This was an artificial stress path. The ramp normally needed
zero wide operations. Neither maximum measured time nor median is a
worst-case execution guarantee.

**Memory.** Measured 24 bytes per input and 64 per retained row on both
targets. One output allocation, plus one temporary reservation on wide
replay. No reallocations. The complementary fixture retained 639,936
bytes and peaked at 772,456 requested bytes excluding inputs. At the cap,
allow 640,064 bytes of rows + 132,552 scratch + 240,024 input bytes =
1,012,640 bytes. Retaining one prior full table brings this to 1,652,704
bytes. Excludes allocator metadata, stack, application state and extra
readers retaining other revisions. Reservation failure was not injected.

## Reproduction and remaining gates

Run `python tools/tempo-study/run.py` from the repository with Rust and
Clippy selected via RUSTUP_TOOLCHAIN, Python 3.10+ and the locked
stats_alloc crate cached locally. It builds an isolated, unpublished
experiment offline, runs release Clippy with warnings denied and enables
release overflow checks. Nine timed batches follow initialization.
Queries include 100,000 pairs per batch. A separate allocation check
covers 100,000 pairs per fixture and out-of-range reads. Its positive
control observed one allocation and one free. All four runs reported
zero query allocations, deallocations or reallocations. Windows host
CPU load before and after each full runner invocation ranged from
6% to 17%. WSL shares the host. Results describe these builds only.

The independent fraction oracle verified 70,130 starts and 420,780 queries
per build at starts and their neighbors. All four output hashes were
`0bc5d739445444a481a61396d194b2f1d47517a1be17b95e4476a2cfb35382c3`.
The large-only and hybrid paths agreed on all prepared rows in the study.
The cases cover duplicate frame ownership, signed ties, positive and
negative range edges and invalid inputs. This is finite evidence.

**Proceed with the arithmetic boundary only.** Leave wide work off the
audio thread, including destruction. Before adopting this approach,
qualify native ARM64, validate the product's map-size and preparation
budgets, and test failure and stale-revision handling in the DAW.
Keep [#862 and #863](musical-time-review.md#downstream-acceptance) open.
Require both consumers green with controls through one integration.
No production change or downstream fix was made.

## Production comparison

[Decision 0016](../adr/0016-musical-time.md) adopts this approach.
Run `cargo fetch --locked` then `python tools/tempo-study/run.py --production`
from the root. This adds the [public API driver](../../tools/tempo-study/production.rs)
to the temporary crate. It compares every projection to the study dump
checked by the fraction oracle and checks active indices and allocation
counts separately. No test instrumentation enters the package.

Windows x86-64, Ryzen 9 5900X, Rust 1.99.1. CPU load went from 40% to
82% during this run. Each cell gives study hybrid then production.
Times are min / median / median absolute deviation / max over nine batches.
Preparation includes disposal. Input construction is excluded. Each
pair measures one lookup in each direction, including all projections.

| Input | Preparation (microseconds) | Pair (nanoseconds) |
| --- | --- | --- |
| single | 0.078/0.124/0.008/0.132 then 0.067/0.070/0.003/0.097 | 39.211/51.079/3.310/54.816 then 39.509/39.669/0.160/42.730 |
| mixed | 16.310/21.632/0.825/25.376 then 11.477/11.651/0.144/15.566 | 68.757/83.747/1.012/86.790 then 61.918/63.077/1.140/68.248 |
| ramp | 1496.000/1764.400/78.700/1846.200 then 1580.700/1668.000/87.300/1864.700 | 116.349/151.361/7.565/158.926 then 133.074/148.996/12.828/190.705 |
| decimal | 1032.500/1316.700/100.100/1521.800 then 972.800/1042.800/65.400/1420.400 | 124.593/148.528/13.550/165.743 then 133.794/152.931/16.836/181.701 |
| midi | 1184.500/1492.200/175.800/1695.100 then 1295.500/1511.400/112.900/1782.900 | 109.791/141.542/20.317/166.858 then 130.018/166.816/36.798/286.184 |
| alternating | 718.400/1146.800/65.700/1352.400 then 936.200/1012.200/64.200/1146.600 | 124.189/144.413/12.628/184.523 then 151.528/184.859/14.041/226.728 |
| dense | 575.500/724.900/141.800/1256.900 then 520.300/681.000/121.900/1031.200 | 109.043/111.228/2.185/161.814 then 126.853/152.320/22.539/187.639 |
| edge | 644.200/793.900/138.900/1103.600 then 628.400/777.500/93.900/1022.700 | 113.694/134.123/16.750/171.843 then 127.969/147.019/10.096/206.204 |
| complement | 112353.500/131739.700/11812.200/164956.800 then 140792.500/149026.000/6660.700/161365.700 | 119.237/135.566/6.047/195.300 then 152.310/201.790/9.947/282.889 |

Production retained 64 bytes per change here. Complementary durations
needed 772,456 bytes at peak and 639,936 after preparation. All nine
read workloads had zero allocator traffic. Several large maps showed
higher pair medians than the in-binary prototype. The loaded sequential
batches do not isolate API overhead. Treat these as observations, not
a latency budget. In particular the 149 ms complementary median rules
out synchronous callback preparation. Native CI repeats the comparison
on both supported architectures. Timing variation is reported, while
arithmetic disagreement or allocator activity during reads fails the run.
