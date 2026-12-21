# 0001 · Exact integer projections

Use 960 ticks per quarter, integral 8,000–768,000 Hz and finite 5–1000
quarter notes per minute. Decode explicit hundredths, MIDI microseconds
per quarter and the exact binary64 value of legacy or computed tempos.
Never infer the source from how a number prints. Reduce Hz / (16 × BPM)
to positive p/q frames per tick. Use ordered piecewise constant rates.

Accept 1–10,001 starts, first at tick zero, strictly increasing. Extend
the first rate before zero and the last after its start. Inputs and
exact outputs must lie in ±2^41 ticks and ±2^40 frames. Reject bad
input, excess counts and failed storage reservations. Return no partial
table. Each segment includes its left endpoint and excludes the next.
At a shared frame select the last eligible change in input order.

For an exact segment origin (T,S), the position at t is S+(t−T)p/q.
The inverse at n is T+(n−S)q/p. Return floor, ceiling and nearest of
the absolute coordinate with exact halves away from zero. Use ceiling
for eligibility, including equality. A change at t is due at n iff its
ceiling frame is ≤ n iff t is ≤ the floor tick at n. Do not compare
through nearest. Moving −0.5 by one produces +0.5, so placement moves
from −1 to +1. Map endpoints separately to obtain a duration.

For integer queries every half threshold compares 2qS to an integer.
Store C equal to twice floor(2qS) plus one for a nonzero fractional part.
C/2 preserves every comparison. Store the intercept C−4pT. Never use
this representative to advance a segment or recover fractional phase.
The 96-bit lower bound plus a strict count of discarded units locates
at most one uncertain threshold. Compare the exact residual there,
using a small common denominator or bounded wide replay. Binary64 alone
and epsilon rules cannot distinguish genuine near misses from equality.

Nearest placement loses at most half an output unit. Tick round trips
through nearest frames recover ticks if every traversed slope exceeds
one frame per tick. The converse holds for slopes below one. Unit slope
with aligned origins gives both. Otherwise collisions are possible.
No guarantee through arbitrary retiming or rounded intermediate points.

Prepare away from rendering. Allocation and final destruction require
an allocator. Reads are bounded, immutable and allocation-free. Keep
clock and snapshot policy with the caller. Require exact reference,
split-invariance, range, collision and native allocation tests. Reopen
for any change to the bounds, preparation, rate sources or projections.

[0002](0002-fractional.md) supersedes the internal intercept representation and adds opt-in extended preparation. Original integer projections and preparation limits are unchanged.

[Caller budgets](0003-resources.md) supersede the count, work and scratch limits.
