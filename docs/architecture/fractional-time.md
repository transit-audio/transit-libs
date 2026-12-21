# Fractional musical time qualification

Historical study at dabc58f. See [production qualification](fractional-production.md)
for the implemented limits, API, native evidence and changes to this runner.
The study results below describe the experimental code. [0016](../adr/0016-musical-time.md) and the
[integer contract](../../crates/time/musical/docs/adr/0001-contract.md)
remain in force. No new package, supported limit or public API. The
[consumer evidence](musical-time-review.md) motivates conversion in both
directions and keeping a beat across an edit. Follow, position ownership,
revision identity and publication stay with the caller.

**Result.** Keep fractional continuation separate from exact integer
placement. A callback can re-anchor using two independently prepared
revisions, even if an intermediate edit never reached the renderer.
No transition table or new synchronization protocol is needed. Exact
placement across revisions needs a joint decision, which is feasible
on demand off the callback. Do not expose a live re-anchor as an exact
placement. This study qualifies a representation, not a public interface.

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
  at the same sample rate for the exact joint calculation. Including ingress, absolute errors are at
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
[kernel](../../crates/time/musical/src/fractional.rs) evaluates

    b + (4p(x−a) + c) / (4q)

using quotient and remainder. Substituting c/4 for z preserves comparison
with every half-integer, hence the output cell. Swapping the axes swaps
p,q and negates c. The segment search compares the actual start ceilings.
For one revision the musical anchor is already integral. For two revisions
take the union of tick starts, A and B their exact frames in the two maps,
and p/q the ratio of the new and old slopes. No intermediate tick is
rounded. An optional batch table is specific to the
ordered pair. It never needs publication. Stop the reachable union when a frame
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

## Live re-anchoring and exact placement

For a playing position, use the inverse segment under the old revision.
Keep its Euclidean quotient and **all** its remainder over 4p. The
quotient selects the new segment because tick starts are integral on
the grid. Project with the same kernel, adding the scaled remainder
before the last division. Preserve a nonzero tail for the final open-cell
test. This takes two searches and at most one additional 123-step
multiply/divide. No intermediate tick rounding or pair data. The caller
pins both maps at adoption. A different old revision needs no rebuild.

For the live calculation, an old inverse representative differs from
the exact tick by at most 1/(4p) grid units. At equal sample rate the new
slope divided by the old slope is at most 200. Propagation contributes
at most 50 grid units. The new origin adds at most 1/4 and the final
midpoint at most 1/2. The tested grid-input bound is 50.75/G frame.
Including half a grid unit of input error gives less than 151/G frame.
Both maps must share a rate. The input and result must be in range.
Validate the same-rate precondition and the narrow output uncertainty
band at ±2^40 before freezing any API. The study checks the representative
against the limit. It cannot certify an exact range decision inside that
band for live conversion.

Within one segment the positive slopes preserve order. Across an inverse
join the two neighboring arguments straddle the exact integral tick in
the correct order because the inverse preserves the grid cell. Across a
forward join either adjacent segment evaluated at the join gives the
same coded cell. A value on the left cannot code above it and a value
on the right cannot code below it. Thus final codes are nondecreasing
even where the raw representatives differ. This does not give the live
path an exact half-tie guarantee.

Binary64 output encodes the midpoint by integer nearest-even bit assembly.
At most 2^−14 frame or 2^−13 tick is added at the respective limits.
On 51,183 live re-anchors and 51,111 forward views, the maximum observed
frame error after binary64 conversion was 0.000040691 in each sweep.
Keep a signed integer plus binary64 remainder separate on ingress when
available. Ordinary binary64 addition at long leads can discard phase.
An opaque coordinate can offer both a display view and signed nearest for
single-map placement. Never round the view to make placement decisions.
For small spans subtract before producing a view, since two distinct
endpoints can display identically. No application-wide wide type is needed.

For an editor or retime, [offline](../../tools/fraction-study/oracle.py)
reconstructs exact prefixes from the retained tick starts and reduced
rates of each map. It walked both maps for each of 51,184 cases and
matched the source oracle and the joint projection. This is reference
code. The number of rows visited is linear, the cost of the rational
arithmetic is not. Native off-thread cost and failure behavior remain
to be qualified. A batch table is optional. The following pair costs
are for that alternative only.

## Capacity and cost

Trial envelope only. Separate table size from preparation work.

* 98,304 starts fit a 6 MiB table at 64 bytes per row, just beyond the
  96,001 required by the drift witness. Two tables and the maximal
  196,607-row union at 80 bytes per row need just under 27 MiB before
  scratch, caller data or overlapping revisions. Live adoption needs
  only the two maps, at most 12 MiB for rows at this trial limit. A
  128-start map retained 8,192 bytes, averaging 22.1 microseconds to
  prepare and drop over 1,000 repetitions on Windows. The development
  builder polls for abandonment at each start and replayed duration.
  Tests interrupt both loops without returning a partial map. One limb
  scan can still delay cancellation. No wall-time guarantee. This is an engineering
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
Host load 39% before and 68% after. Preparation including drop at the cap
took 8.52 / 9.47 / 11.13 ms (minimum / median / maximum of nine).
The long witness retained 6,144,064 bytes. The timed read trials used
101 batches of 1,024 reads with placement or binary64 exit. The paired stress table uses
synthetic near-unit coefficients to force the bounded long multiply at
maximum search depth. It measures cost separately from accuracy.

| Operation | Batch mean ns, min / median / max | Largest observed single ns |
| --- | ---: | ---: |
| Forward | 242 / 316 / 943 | 154,300 |
| Inverse | 224 / 280 / 654 | 80,400 |
| Live re-anchor | 517 / 645 / 1,248 | 39,700 |
| Optional pair stress | 2,380 / 2,622 / 3,006 | 50,600 |

The timer includes host scheduling noise. These are observations, not
hard deadlines. All measured reads, including invalid requests, had zero
allocator traffic. The reference pair builder is outside these timings.
Keep the [downstream gates](musical-time-review.md#downstream-acceptance)
and the separate integer adoption schedule unchanged.
