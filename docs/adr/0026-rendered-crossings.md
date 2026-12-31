# 0026 · Musical positions and crossings in rendered audio

Status: Accepted for implementation. No change to a previously
accepted contract. Builds on [0016](0016-musical-time.md) and
[0017](0017-fractional-time.md).

## Decision and scope

A clip start, note, automation point and click at the same musical address
must agree on the first output frame reaching it. A line through rounded
session sample endpoints cannot do that across an authored tempo change.
A zero sample span also cannot distinguish a hold from slow movement.
Give all consumers the same immutable frame mapping and crossing record.

The caller supplies the rate actually rendered, boundaries, run identity
and event data. It owns tempo control, join, chase, releases, transport,
source playback speed, recording, history, publication and editing.
This operation neither estimates a rate nor decides when to start or stop.
It maps an already chosen stretch in **output** frames. A different render
grid requires the caller to establish one presentation transform first.

## Inputs and exact domain

- One run and map revision per request. Supply opaque unsigned 64-bit
  identities and an unsigned 64-bit first output frame plus unsigned
  32-bit frame count. Require a representable exclusive end. A continuation
  must match identity, cycle, next frame and coordinate system. Never
  accept a previous run's cursor. Explicit entry begins a new sequence.
- Use 960 ticks per quarter and 40 ticks per MIDI Clock pulse. One signed
  integer code per coordinate, in units of 2^-70 tick, matching the
  [fractional grid](../../crates/time/musical/docs/adr/0002-fractional.md).
  Admitted unwrapped phase, arrangement phase, cycle endpoints and event
  positions lie within ±2^41 ticks inclusive. Integral ticks are exact.
  Multiply pulses by 40 before admission. Accept finite binary64 values
  only when exact in the requested unit on this grid. Normalize signed
  zero. Report off-grid and out-of-range separately, including tiny nonzero
  values. No implicit narrowing of a controller's arbitrary real number.
- A supplied advance is zero for hold or positive through **4 ticks per
  output frame** inclusive, on that grid. This proposed ceiling gives
  twice the maximum nominal 16 × BPM / Hz at 5–1,000 BPM and
  8,000–768,000 Hz. Confirm correction extrema before adoption. A nominal
  binary64 pulse step at the slow end is above 2^-19 pulse, so its low
  bit after scaling by 40 is at least 2^-68 tick. Arbitrarily small
  corrections or initial phases need an explicit caller decision if
  off-grid. Report this incidence in replay. Never silently snap a join.
- Give each value a unit at ingress. Internally use signed tick codes.
  Separately offer explicit quantization of a finite in-range binary64
  phase to the nearest grid point, ties even. Return the code, original
  bits and unit, and exact signed discarded residual as integer times
  a power of two in ticks (zero uses exponent zero). Never apply it
  implicitly or to sample anchors. Boundaries below specify directed
  admission for those instead.
- A coordinate system is the caller's u64 identity for the presentation
  frame origin, sample rate and musical origin. Changing any requires
  a new identity. Lap identity is a u64 cycle revision and u64 lap
  number starting at zero. Reject overflow. A cut holds an absolute
  frame, optional new advance, optional replacement or removal of a
  phase bound and one opaque u64 label. Group equal-frame labels as
  a contiguous range in caller order. At most one update of each kind
  per frame. Cuts must be sorted and inside [first,end). The caller splits the request at each cycle-revision cut and starts a continuous request at that cut.

## Map once

Map accepts entry or cursor, rate, cuts, cycle, optional bound and
caller budgets. **No event index.** Return immutable nonempty segments
[first,end), first-frame interval descriptors, last rendered, next due,
first unserved frame and continuation. Support a view restricted to
any completed frame prefix with its corresponding cursor. An empty
request checks context and changes nothing.

1. A fresh entry (including locate) consumes only its starting coordinate.
   Continuous entry preserves unwrapped phase Q, previous rendered
   arrangement coordinate u, accumulated shift and incoming advance.
   It accepts a replacement cycle or none with a new cycle revision
   and lap zero. Cancel any prior pending wrap and recompute from u
   and that same advance using the new cycle. Thus disabling at u=10
   with advance 2 consumes (10,12], including 11. Reject enabling a
   cycle with u already at or above its end unless the caller locates.
   A normal continuation matches run, map, system and cycle exactly.
2. Active cycle [A,B) requires A < B. Allow starting below A with
   pending activation on reaching A, retaining the ordinary interval.
   Reject an initial coordinate at or above B. Once active, require
   the effective advance ≤ B−A. Reject skipping a whole cycle on
   activation. Callers must provision the shortest loop for their
   fastest rate or handle explicit exhaustion.
3. Within a constant stretch Q(f) = Q(a) + (f−a)v. Carry exact codes
   across all cuts. Rebase at each request and segment without rounding.
   A cut at g changes the outgoing advance from g to g+1 only. Supply
   an optional absolute unwrapped upper bound P on the grid at least
   Q(g) on installation. After cuts use d = min(v,P−Q(g)) when
   bounded, otherwise v. Q(g+1) = Q(g)+d. Keep the requested v even
   during hold. A rate change alone cannot release the bound. On
   removal resume from the current phase. No spreading over a callback.
4. Report the first frame at P under each installation (g if already
   there, otherwise the destination of the reaching step, even on
   equality). Report that arrival before applying destination cuts.
   At an exclusive end keep it pending. The incoming step consumes
   through P, later zero advances consume nothing. Apply the cycle to
   the bounded destination only. If P lands on B, consume the wrap
   once, then hold at A. Split where the effective advance changes,
   on wraps, activation, cuts and request boundaries. Each segment
   records exact start, actual d, configured v, bound, shift, lap,
   label range and first interval descriptor. Interior ownership is
   derived by advancing d. Represent pending transitions in the cursor.
5. At the exclusive end return unwrapped Q, the **wrapped** arrangement
   coordinate and pending-wrap flag without incrementing committed lap.
   With [0,4), u=3.5 and d=1, report 0.5 pending, never 4.5 as the
   next arrangement address. Continued rendering uses that 0.5.
   End suppresses both pieces of the crossing, including the old tail.
   Caller owns releases at End and stores any resume position separately.
6. Checked signed 128-bit phase arithmetic suffices. Bounds are 2^111
   codes, one request adds at most 2^104, and shifts are differences
   of bounded phases. Check the successor, including its prospective
   wrap and lap, before committing a frame. From zero at four ticks
   per frame at most 2^39 advances fit, about 8.29 days at 768 kHz.
   A loop does not extend that bound. At unchanged zero rate the
   frame counter still limits duration. End or explicitly re-enter
   before exhaustion. Binary64 views round once to nearest even.

## Event ownership

| Frame | Ordered consumed set |
| --- | --- |
| Explicit first entry at x | Singleton {x}. Earlier opening material belongs to caller chase. |
| Previous endpoint u, current x greater than u | (u,x] |
| First held frame reached from below | Same (u,x], exactly once |
| Unchanged unwrapped Q, including later held frames | Explicit empty set, zero events |
| Raw position B+r before wrapping | Old lap (u,B), then new lap [A,A+r] |
| End, refused frame or exclusive end | No frame and no consumption |

The wrap row precedes all hold and ordinary rows. Equal arrangement
positions one cycle apart consume the full cycle. Each descriptor is
empty, a singleton, one interval or two ordered intervals with their
lap IDs and explicit open/closed flags. Exclude B and
include A even at zero remainder. Allow one full cycle of advance.
Reject an excessive outgoing advance before accepting its source frame.
No positive span, held flag or empty event list substitutes for the
interval descriptor. The same immutable intervals go to every reader.
A reader never empties another reader's cursor. The caller orders old
events, releases, chase and new events. Coincident events retain caller
order within each group. A hard End before a wrap produces no new lap.

For a positive slope locate a crossing by exact signed ceiling division
from the anchor with the lap shift restored, then check coverage and
membership, including the segment's first-frame interval. On hold only
the first interval can be nonempty. A recorded placement uses nearest
absolute coordinate, exact half away from zero for either sign. Crossing
and placement are separate operations.

## Authored time and caller obligations

Keep the existing prepared map authoritative for authored local playback,
including its exact change predicates. Never approximate an authored
rational segment by admitting a fitted slope. This proposal covers the
supplied-rate path. For local integer events use the map's at-or-after
frame directly. Share the ownership convention at a handover. The caller
must resolve the last consumed address and certify the new starting phase
before switching. No implicit conversion from an approximate view.

For followed playback use the proposed
[exact grid queries](../../crates/time/musical/docs/adr/0007-grid-thresholds.md)
under one pinned revision. Off-thread index preparation converts an
integer sample S to ceil(G T(S)) with G = 2^70, preserving sample,
revision and exact-equality bit. A grid phase c reaches S iff c is
at least that code. For example, at 48 kHz and 120 BPM sample 1
requires ceil(G/25). At tick 1 + 2^-70 the first eligible frame is
26, not 25. At −1 + 2^-70 it is −24, not −25.

Use exact off-thread ordering for cycle membership and collisions.
Compare samples by original ordinal, grid addresses by code, and
mixed pairs by the ceiling then the equality bit. In a common cell
the off-grid sample precedes the grid point. Two integer samples
cannot share a cell at these slopes. Break true ties by caller order.
Precompute eligible subranges for [A,B), including eligible off-grid
events with code equal to the open upper endpoint code. The old lap
consumes those on crossing B. Exclude events truly at B or before A.
At new lap entry include eligible events at A. A fresh entry at a
sample anchor retains its exact identity for singleton membership.
If pending activation begins below A, use the unfiltered approach
interval through entry before applying the lap filter on subsequent
frames. Rebuild filters on revision changes. Reject collapsed code
cycles. Exact comparisons against a single grid phase do not imply
an exact rational lap duration. The proposed cycle length is the
difference of directed endpoint codes. Its deviation is less than
one code per lap. For R output frames starting at A and loop
length L in codes, deviation measured in equivalent constant-pace
frames is below R/L after any complete laps (advance cancels).
More generally the fractional error in total loop travel is below
1/L, not a wall-time prediction under varying rates or holds.
At least 2^70/9600 − 1 codes separate distinct sample anchors, so
the fraction is below 8.14e-18. End-reaching and membership stay exact
on every lap by directed comparisons. Each lap's source range is
exactly [start,end) in samples, even where presentation skips or
repeats individual reads. No rational-duration alternative.

Immediately after fresh sample entry the lower test excludes the
original anchor itself. On positive advance include later keys in its
cell by their exact order even if their code equals the starting code.
On hold the descriptor stays empty. Carry the exact lower anchor up
to the first positive advance.

At a rendered arrangement code c read floor(F(c/G)), in signed session
samples. For sample cycles clip reads to [start,end−1] once active,
with exact old end and new start for split sample ranges. For general
cycles clip to [floor(F(A)),ceil(F(B))−1] using the original endpoints.
The first frame reaching S is its crossing, even if a high advance
skips reading S itself. A following reader must not interpolate sample
endpoints across tempo changes. Project with one row search and bounded
affine evaluation per requested phase. Fail on range or revision error.
Recorded placement of a tick address to a session frame uses the
map's absolute nearest projection and remains outside enumeration.

## Enumerate independently and commit one prefix

Each enumeration takes the same immutable candidate segments, a
requested frame prefix and one verified sorted index. Return ordered
(frame,lap,event) occurrences, charges and first unserved frame.
Repeat without consuming other readers' state. Generated readers
such as a click are caller code. They take the first beat satisfying the descriptor's
lower test and emit in order while the upper test holds, once per
lap piece. The caller supplies a bounded meter lookup and charges the
beat visits and output to that reader. No whole-session index needed.

Use the minimum first unserved frame F across mapping, all enumerators
and projections, with completion contributing the exclusive end.
Before publishing any side effect restrict every result to [first,F),
including successful readers. Commit the corresponding map cursor.
No reader emits a partial frame. Restriction equals enumerating only
that prefix with identical budgets because no decision for a frame
examines a later frame's occurrences. No entry, wrap or bound arrival
at F is committed. Retry a capacity failure from F with the original
pending transition, or let the caller end there.

## Normative charges and failure order

Require u32 ceilings and actual storage lengths. Setup rejects bad
identity, input bounds, revision, shape or endpoint before committing.
Prepared indexes bind map revision, coordinate system, cycle revision
and exact cycle, independent of playback run. A locate reuses the
index. A full-cycle advance from an off-grid sample whose ceiling
equals the cycle end is refused if the wrapped grid point is still
at the exclusive end. Never manufacture a second lap.

Map charges one frame. Reject a header before that frame or at or
beyond the request end without charging that cut. Charge every cut
at this frame before checking duplicate updates. Then check
cut validity, arithmetic and cycle in order, then one output slot
per new segment. Inspect at most one additional cut header per frame
for grouping, included in its frame charge. No speculative scan into
a later frame. Enumeration charges one segment visit and
one search per nonempty interval piece restricted to the requested
prefix. The first descriptor supplies its own pieces (two on wrap).
The remaining constant-advance interior is one monotone piece ending
at its last rendered coordinate. Empty intervals incur no search.
Charge each lower-bound probe in the eligible sorted range (half-open
binary search, floor midpoint, discard through midpoint when below).
Scan forward once charging each inspected key, including the first
failing upper test. Assign each match to its first frame by exact
ceiling division or directly to the descriptor frame. Charge one
output per match. No search per frame. If the search or a scan probe
cannot be paid, the first unproven frame is the piece start or the
last matched frame if any (more ties may remain). If a known output
cannot be paid, discard that frame and stop there. Prefix equality
concerns committed occurrences, not the charges of a shorter request.
Check before access. Do not charge index work to mapping. Report attempted
frame, exhausted dimension or malformed input and actual charges
including work on a rejected frame. Output beyond returned lengths
is scratch. No allocation, locks, callbacks or unbounded catch-up.

## Independent acceptance plan

- An independent author working from this record without source access
  enumerates every frame with arbitrary-precision
  rational coordinates, wraps by interval membership and tests every
  event directly. Use the difference of independently computed endpoint ceilings
  for each lap shift and exact rational order for membership. Pin
  samples [0,1) at 768 kHz and 5 BPM. The length is ceil(2^70/9600),
  about 0.8933 code above rational. After two laps check a key one
  code above A. Use no production splitter, ceiling helper, phase
  codes or conversion routines in the oracle. For authored projections
  integrate exact source ratios independently. Compare all coordinates,
  lap IDs, ordered events, first crossings, prefix, successor and cause.
- Exhaust all partitions through eight frames for rates 0, 1/2, 1, 2, 4 and one code
  ticks per frame, start positions −1, 0, 1/2, cuts at each frame,
  equality and one-grid-unit neighbors. Include cycles of length 1 and
  2, exact wrap and remainder, first entry held, last 9.9 to held 10.1
  pulses (event 10 once), then repeated holds, End on that frame and
  End on a wrap. Compare successful runs after coalescing incidental
  cuts. Test the same transitions across genuine rate and meter changes.
  Include pre-cycle entry at A and overshoot, and a held start below A.
- Pin initial pulse 1 and step 1/1024 + 2^-53 pulse. After two frames
  require exactly 1 + 1/512 + 2^-52 pulses even across two callbacks.
  Repeated binary64 additions lose the last term. Include long seeded
  runs across many laps, frame ordinals above 2^53, signed half ties,
  subnormals, range endpoints, extreme anchors and counter exhaustion.
- Include four plus one code (refusal), resume from hold, advances of
  exactly one cycle, bounds below/on/above a step and simultaneous
  wrap or cut, pending wrap followed by End, continuous loop edits,
  negative sample anchors, mixed same-cell ordering, and tiny explicit
  quantization. Sweep two readers exhausting in opposite order, generated
  beats, prefix views and coincident failure priorities.
- Cut every output buffer and work limit immediately before, at and
  after each frame, including a wrap with many simultaneous events.
  Compare concatenated retries with unlimited test storage. Inject
  wrong revisions, malformed indices, zero frames, stale cursors,
  oversized advances and impossible successors. Kill mutations using
  floor, rounded re-anchoring, inclusive B, repeated entry and partial
  writes. Verify no access beyond lengths and no allocation.
- Downstream, capture pre-change event scans and deliveries separately.
  During a stationary hold require both internal and external MIDI to
  consume nothing after entry. A transition into hold still consumes
  its interval. A tempo change inside a followed stretch must align
  note, clip start, click, automation and plugin position. Test unit
  pace, positive motion with zero rounded sample span, and all block
  origins. Preserve #862 absolute tempo/meter boundary independence and
  #863 tick-19 pedal restore with exact-scale controls as separate
  integration gates. No claim about audible duplicates without replay.

Apply the [numerical matrix](../architecture/numerics.md) before use.
Record seeds, first divergent frame, inputs and compiler, work and memory
maxima and release costs for sparse, dense, held and wrapping fills.
Measure against caller budgets before selecting capacities. Migrate
readers together after shadow comparison. Reopen for unsupported joins,
projection gaps, inadequate range or missed callback budgets. No existing
API is superseded.
