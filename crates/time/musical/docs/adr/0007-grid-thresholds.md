# 0007 · Exact grid thresholds for sample anchors

Accepted amendment to [0002](0002-fractional.md), for
rendered crossings (0026).
No existing operation changes. No new tempo source, table or live
re-anchoring guarantee.

## Purpose and surface

An integer session sample can be off the musical grid. Inverse conversion
through a binary64 view can move its crossing. Provide two checked
operations on one immutable prepared map, with G = 2^70.

1. For integer sample S return the signed i128 **first tick code**
   C(S) = ceil(G T(S)), and whether equality holds, where T is the
   exact inverse in ticks. Retain S as provenance. The caller associates
   this result with the pinned map revision at index preparation.
2. For an exact signed i128 tick code c return the existing whole-frame
   projection of F(c/G), including **floor**, first eligible frame
   (ceiling) and nearest (absolute ties away from zero). F is the
   exact forward map. No second binary64 ingress. An application
   reading the session uses floor. This does not specify interpolation.

Preserve ±2^41 ticks and ±2^40 frames, inclusive. Check the input
before projection and the exact output before taking any rounded
result. Outward residuals at a limit give Range. Never saturate.
A caller may not use a code from a different revision. Hold the same
map for index construction and evaluation. Existing integer methods
remain preferable for integer queries.

## Why the current prepared rows suffice

For a segment beginning at tick t and exact frame s with slope p/q,
compare F(c/G) with any grid frame d/G. The sign is that of

    2qGs + 2p(c − Gt) − 2qd.

Only the first term can be nonintegral. The prepared phase represents
twice its floor plus a bit indicating a nonzero fractional part,
relative to the stored due origin. Against any integer threshold,
equality and strict order survive. Doubling the entire comparison
makes every uncertain cell an odd value between consecutive even
thresholds. Inverse comparisons reverse the inequality through the
positive slope. The same argument covers negative coordinates, changes
exactly on a grid point and half a whole frame because G is even.

Use the existing raw-code forward and inverse segment evaluators.
Their grid floor and nonzero residue determine the ceiling exactly.
Use Euclidean floor for negatives. An odd cell is evidence of a strict
inequality only. Never propagate its midpoint as an exact new origin.
Locate the governing segment by tick start or first eligible frame
code, including equality on the right segment. Do not form the large
absolute products in the proof at runtime.

## Cost and ownership

One immutable row search per query (at most ceil(log2(rows+1))
binary decisions using ordinary halving), one rebased affine operation
and fixed-size integer rounding. Reduce before multiplying using the
existing quotient/remainder path. The 123-iteration wide fallback
cannot occur in either single-map query. Here q < 2^53 and
p ≤ 9600q < 2^67. Both directions multiply a reduced remainder by
the opposite factor, strictly below pq < 2^120. No allocation,
locks, exact prefix replay or
additional retained bytes in the map. Preparation of the map retains
[0004](0004-policy.md) limits. Charge each sample anchor separately
to the caller's off-thread index construction. Per-frame projection
is optional and costs one query per distinct requested phase. Share
its result among readers. Measure before relying on it at audio rate.

## Acceptance

An independent author integrates the exact tempo ratios with arbitrary
precision from this text. Compare signs, equality flags, floor, ceiling,
nearest and refusal at every join and adjacent grid codes for all three
tempo sources. Require for every admitted pair that C(S) ≤ c exactly
when floor(F(c/G)) ≥ S. Test C(S)−1, C(S), C(S)+1, negative samples,
sub-frame slopes, long prime-denominator chains, ties, both range
limits and extrapolation before zero. At 48 kHz and 120 BPM sample 1
maps to ceil(G/25). At codes ±G+1 first eligible frames are 26 and
−24. Kill mutants converting through binary64, using truncation for
negative floors, discarding the residue or changing segment equality.

Repeat existing integer and fractional pins, allocation probes, large
map and cancellation fixtures and the native matrix. Measure worst
search depth and fallback frequency on sparse and dense revisions.
Reopen on any budget miss, unsupported input precision or evidence
that a different projection is needed. No inference about exact
round trips through a displayed coordinate.
