# Fractional musical time qualification

This is a development study. [0016](../adr/0016-musical-time.md) and the
[integer contract](../../crates/time/musical/docs/adr/0001-contract.md)
remain in force. No new package, supported limit or public API. The
[consumer evidence](musical-time-review.md) motivates conversion in both
directions and keeping a beat across an edit. Follow, position ownership,
revision identity and publication stay with the caller.

**Result.** Keep the signed fixed-point representation and shared affine
evaluation as candidates. Reject composition of independently prepared
phase representatives. An exact joint threshold fixes that defect. It
requires preparation specific to the two revisions. Before freezing an
interface, qualify bounded native preparation of those thresholds and
agree how the caller can pin the matching transition before a live edit.
The current study demonstrates the read algorithm with reference-prepared
pairs. The existing integer map cannot supply the missing phase afterwards.

## Representation and accuracy

Use 2^70 grid units per tick and per frame (G). Keep the signed integer
coordinate in i128. The existing rate, tempo and position domains apply.
Decode binary64 bits including the sign and subnormals. Reject nonfinite
or out-of-domain values. For 24-pulse MIDI Clock multiply the significand
by 40 **before** shifting. For instance binary64 0.1 times 40 rounds to
4.0 in binary64 and loses the original offset. Signed grid inputs also
allow split coordinates without losing local precision at long leads.

A real result in grid units is represented by twice its floor, plus one
only for an open cell. Its midpoint view has error at most 1/(2G).
Every integer and half-integer in the original units is a grid point.
The code preserves the side of each threshold, including equality. Only
the final placement operation rounds to an integer, halves away from zero.
Return the cell information with the value. Converting to a plain float
before placement can destroy it. The representation does not promise a
correctly rounded binary64 display value or an exact rational export.

* Binary64 ingress contributes at most 1/(2G) input units. All binary64
  coordinates of magnitude at least 2^−18 are exact on this grid. For
  pulses, the factor 40 gives three extra binary places. Smaller inputs
  cannot reach a half unit or a nonzero change, even at 9,600 frames
  per tick. Sub-grid positions can collapse to zero. Never infer boundary
  eligibility from the fractional view.
* Maximum slopes are 9,600 forward, 2 inverse and 200 between revisions
  at the same sample rate. Including ingress, absolute errors are at
  most 9,601/(2G) frame, 3/(2G) tick and 201/(2G) frame respectively.
  All are below 2^−8. These are analytical bounds for accepted positions.
* On grid inputs a round trip using the outer endpoint of an open cell
  for re-entry incurs at most one grid unit before the second projection.
  Including its final midpoint error the bounds are 2.5/G ticks and
  9,600.5/G frames. Add the initial half-grid input uncertainty for
  binary64. Both projections must be in range. No repeated feedback
  or accumulated drift guarantee follows from one round trip.
* The exact piecewise map is continuous with positive slopes. The coded
  view is monotone with grid quantization. Exact left endpoints belong
  to the new segment. A shared endpoint gives identical output under
  the same revision, so adjacent half-open intervals tile. A redundant
  split preserves the same real function and hence the same code.
  Enumerating changes could traverse sorted starts with those same
  comparisons. No change iterator, clock or meter policy is introduced.

## One projection

[run.py](../../tools/fraction-study/run.py) uses the package's rate
decoder, residual accumulator and preparation filter in a temporary build.
It scales durations before the 96-bit filter and stores an origin relative
to the first eligible grid point. The filter uncertainty in threshold
units stays below 98,304 × 2^54 / 2^96. The small denominator cutoff falls
from 2^58 to 2^56 so even 17 bits of residual count times 54 multiplier
bits fit under 128 bits. Run bounded exact replay only during preparation.

For grid input x, anchors a,b, positive reduced slope p/q and exact
origins A,B, set a = ceil(A), b = ceil(B). Define z = q(B−b)−p(A−a).
Store c = 2 floor(2z) plus one if 2z is nonintegral. The single
[kernel](../../tools/fraction-study/kernel.rs) evaluates

    b + (4p(x−a) + c) / (4q)

using quotient and remainder. Substituting c/4 for z preserves comparison
with every half-integer, hence the output cell. Swapping the axes swaps
p,q and negates c. The segment search compares the actual start ceilings.
For one revision the musical anchor is already integral. For two revisions
take the union of tick starts, A and B their exact frames in the two maps,
and p/q the ratio of the new and old slopes. No intermediate tick is
rounded. The paired table must be built from both original rate sequences
and bound to that ordered pair. Stop the reachable union when a frame
limit is passed and validate the exact output. The reference fixtures
only contain reachable starts.

Two failures distinguish the guarantees.

1. At 48 kHz start both revisions at 72 BPM. At tick one change to 120
   in A and 48 in B. The shared start is 125/3 frames. Old frame 42
   maps to 125/3 + (42−125/3) × 5/2 = 42.5. Composing independent phase
   representatives placed at 42 even with an unrounded intermediate.
   The joint threshold places at 43. The rejected method is retained as
   a negative control in [oracle.py](../../tools/fraction-study/oracle.py).
2. A sum just above frame 55,229 carried across a grid boundary in the
   discarded fractions. A boolean correction put the segment one grid
   unit early. Taking the ceiling of the full code fixes the lookup.
   Modular duration fixtures put starts on both sides of an integer by
   less than 2^−200 frame and check the unchanged integer crate too.

Rebase before multiplication. A single slope has p < 2^70 and q < 2^53.
Paired numerator and denominator are below 2^123. Divide the displacement
by q first. The integral product fits by the slope and position limits.
The remainder product uses checked multiplication or 123 fixed steps with
intermediates below 3q. Four times its remainder plus the phase fits i128
because −4q ≤ c ≤ 4p. Reads use a slice binary search, at most 19
comparisons for the largest union, and bounded integer work. No locks,
allocator, system calls or wide replay in the projection. Timing and
instrumentation belong to the driver.

## Capacity and cost

Trial envelope only. Separate table size from preparation work.

* 98,304 starts fit a 6 MiB table at 64 bytes per row, just beyond the
  96,001 required by the drift witness. Two tables and the maximal
  196,607-row union at 80 bytes per row need just under 27 MiB before
  scratch, caller data or overlapping revisions. This is an engineering
  trial budget, not evidence of an application memory allowance.
* Retain the [existing study's](tempo-preparation.md) conservative
  331,380,000 limb-visit allowance for updates and comparisons. A
  9,999-start complementary map took 34,382,195 visits. A 98,303-start
  complementary map hit the budget after about one second on Windows.
  It returned no table. The study reuses Storage to signal this outcome.
  Distinguish resource exhaustion from reservation failure before adoption.
  Count alone cannot guarantee successful preparation.
* [capacity.py](../../tools/fraction-study/capacity.py) evaluates joint
  preparation separately with Python integers. Bound each prefix below
  by truncating durations at 160 fractional bits **after** grid scaling.
  Track a strict upper error in discarded units. For a joint comparison
  subtract the upper old bound from the lower new bound, and conversely,
  with the corresponding coefficients. The width in doubled threshold
  units is below 2 × 2^123 × 2 × 196,607 / 2^160 < 1. A straddled
  threshold requires exact evidence. A 4,096-bit trial denominator cap
  models a limited exact path. This is not a measured Rust scratch bound.
* The reference model completed the long witness, a 196,607-start union
  and 98,304 distinct-rate starts. Independent bounded prefixes alone
  rejected a constant-offset pair at index 87. Carrying the intercept
  across equal ratios completed it. Swapped rates rejoining at unit
  ratio failed at index 261. Keeping the exact difference B−A while
  affordable completed all 98,304 starts. Neither shortcut guarantees
  success on every pair. Reject unresolved thresholds before publication.
  The paired builder still needs a native, measured work budget and
  explicit failure tests. Python preparation is never callback code.

## Reproduction

Run from the root with Python 3.12 and the locked development counter.

~~~sh
cargo fetch --locked
python tools/fraction-study/run.py
python tools/fraction-study/capacity.py
~~~

The [driver](../../tools/fraction-study/proof.rs) tests ten map pairs,
signed ties, neighbors of joins, repeated endpoints, redundant splits,
range errors, round trips and the 135 BPM, 9/128 pulse witness (62.5
frames, placement 63). It compares all three integer decisions against
the landed crate for every whole input from −2,048 through +2,048 in both
directions on each source map. The exact rational oracle separately
checks the output cells, including 51,111 forward, 51,183 inverse and
51,184 paired queries. Maximum errors for those sweeps were respectively
4.236, 4.235 and 4.235 × 10^−22 or less in the output unit. Following
2^34 ticks at 93.75 BPM with 96,000 alternating one-tick durations at
144 and 120 BPM produced exactly 549,758,013,888 frames. All 96,001
positions from the lead through the endpoint were checked.

Only after numerical verification does the runner compare the digest of
the signed decimal records against the pinned digest. CI runs this on
native x86-64 and ARM64 with the minimum and stable compilers. Equality
of finite dumps is evidence for those builds, not a proof across future
compilers. No host floating arithmetic is required by the projection.

Windows x86-64 Ryzen 9 5900X, Rust 1.99.1, overflow checks enabled.
Host load 34% before and 21% after. Preparation including drop at the cap
took 8.19 / 8.53 / 8.70 ms (minimum / median / maximum of nine).
The long witness retained 6,144,064 bytes. The timed read trials used
101 batches of 1,024 reads with placement. The paired stress table uses
synthetic near-unit coefficients to force the bounded long multiply at
maximum search depth. It measures cost separately from accuracy.

| Operation | Batch mean ns, min / median / max | Largest observed single ns |
| --- | ---: | ---: |
| Forward | 288 / 326 / 933 | 108,600 |
| Inverse | 214 / 226 / 538 | 120,300 |
| Pair stress | 2,364 / 2,468 / 2,914 | 82,700 |

The timer includes host scheduling noise. These are observations, not
hard deadlines. All measured reads, including invalid requests, had zero
allocator traffic. The reference pair builder is outside these timings.
Keep the [downstream gates](musical-time-review.md#downstream-acceptance)
and the separate integer adoption schedule unchanged.
