# 0002 · Fractional positions

Preserve [0001](0001-contract.md) integer placement, signed ties and eligibility.
Use a grid of G = 2^70 units per frame or tick for the same threshold
proof. A cell code is twice the grid floor plus one for an open cell.
The prepared origin is relative to the first eligible grid coordinate.
Store the signed phase after subtracting this coordinate, including
any carry across a grid boundary. The omitted residual stays in the
96-bit preparation filter. See the repository fractional study for
the derivation and the live vs exact half-frame witness.

Binary64 inputs use integer bit decoding. Scale clock pulses by 40
before quantization. Keep signed nearest separate from binary64 views.
Live same-rate re-anchoring carries the inverse remainder through the
forward map. Only fractional continuation is supported. Reject ambiguous
limit decisions. Use a joint rational comparison off-thread to place
stored integer frames. No pair lifetime, intermediate musical rounding
or silent saturation. Neither API chooses clock or editing policy.

The original constructor retains 10,001 starts. Extended preparation
can request up to 98,304 starts, 6 MiB of rows on qualified 64-bit
targets. Limit wide replay separately and fail explicitly on work,
cancellation or storage exhaustion. Keep old maps usable in every case.
Qualify the exact path separately from read timings. Reopen before
changing capacity, accepted precision, error behavior or resource bounds.

Bulk edits can move hundreds of thousands of stored positions. Prepare
one optional edit-local union of the two maps. Use the same affine
projection, with an exact decision at each unresolved joint phase.
The context owns at most 196,607 rows and is never needed by playback.
The single-position path retains a cheap filter and exact replay on
demand. Use monotone nearest placement in both cases. Recover the
whole-coordinate half thresholds by projecting the prepared phase
directly to avoid extra wide divisions on integer-only paths.

## Accepted inputs and errors

Use the original rate, tempo and signed position domains. A fractional
argument is finite binary64. A MIDI Clock pulse is exactly 40 ticks.
A live request needs an in-range base frame and a finite signed
remainder of magnitude below one. Reject outward remainders at either
limit, including subnormals. All cross-revision operations require equal
sample rates. Keep both revisions pinned during a live re-anchor.

Let G = 2^70. Grid positions use signed integer coordinates. At binary64
ingress the error is at most 1/(2G) in the corresponding tick or frame
unit. Pulse scaling precedes quantization. Coordinates too small for
exact decoding on this grid are close enough to zero that they cannot
affect nearest integer placement. Single-map absolute errors are at most
9601/(2G) frames forward and 3/(2G) ticks inverse. A binary64 view adds
at most 2^-14 frame or 2^-13 tick. The pulse view adds at most 2^-18
pulse after division by 40. Differences subtract cell codes before
conversion, so the two input errors add, plus at most 2^-13 frame or
2^-12 tick for binary64 conversion. Keep raw positions for round trips.
There is no lossless round trip through a binary64 view.

The live estimate before binary64 conversion is within 151/G frames,
including split input quantization. Outside the 302 half-grid guard,
accept or reject by the signed frame bound. Inside the guard, grid-exact
ingress and two even phase codes certify the decision. Otherwise return
UncertainRange, including for ambiguous exact endpoints. A known invalid
position returns Map(Range). The live guarantee is per call. Do not
accumulate guarantees across edits. Exact placement instead decides
both limits and signed half ties with replay when needed.

## Off-thread bounds

| Operation | Wide visits | Maximum requested scratch |
| --- | ---: | ---: |
| Prepare map | 331,380,000 | 1,302,560 bytes |
| Place one stored frame | 1,048,576 | 24 KiB |
| Prepare bulk retime | 16,777,216 | 96 KiB |

A visit updates or compares one occupied limb slot. The last two paths
also bound the slot count at 2,048 and 8,192 respectively. Tables cost
64 bytes per start and 80 bytes per reserved union row on qualified
64-bit systems. The union reserves old count + new count - 1 rows.
Figures exclude input, allocator overhead, stack and any other revision.

WorkLimit covers exhausted work or slot budgets, Map(Storage) a failed
reservation, Cancelled the caller's stop request. Cancellation is
cooperative between changes and replayed durations, never an interrupt
during a limb scan. Cross-revision operations can fail even when both
maps prepared successfully. No partial table, clamping or fallback to
live estimates. Successful exact placements preserve non-decreasing
order. A bulk context needs neither map after preparation.

[Caller budgets](0003-resources.md) supersede the count, work and scratch limits.

[0007](0007-grid-thresholds.md) adds exact grid threshold queries.
