# 0030 · Played output history

Revision 2 for transit-time-rate-map. Keep one finite history of actual
output. [0026](0026-rendered-crossings.md) remains the sole mapping
arithmetic. Extrapolating before retained output can invent a recording
start or a heard playhead. A speculative next frame is never evidence.

## Contract

One single-owner circular buffer of caller-provided entries, prepared
before processing. Capacity is positive and explicit. One output epoch
and unsigned absolute output frames, independent of musical runs. Reset
to a fresh epoch and initial frame in constant time. Do not clear on
a transport restart. Reject old epochs. No synchronization in this module.

Frames are those of the appended 0026 requests. Bind one coordinate
system identity and grid per epoch. Refuse another grid. A caller with
a converter maps directly in device frames or projects the device
frame into the chosen grid by its own integer rule before lookup.
No rescaling here.

Append one complete nonempty [first,end) stretch at the previous end.
Require representable exclusive end. A stretch is either stopped or a
committed portion of one 0026 segment with its exact mapping, run,
revision, cycle identity and optional opaque part label. A held position
is playing. Split at changes of any of these, even within one block.
Store mapping values by copy, never borrowed buffer addresses. Keep
a sample entry's anchor as provenance at its frame.

Refuse a gap, overlap, foreign epoch, uncommitted suffix or invalid
endpoint before mutation. Pass the exclusive committed end (minimum
across readers and output) to every played append. A segment extending
beyond it is refused intact. Supply clipped prefix segments to retry.
Explicit stopped spans fill known silence.
A missing history interval of unknown extent requires a fresh epoch.
First extend the last entry to the new u64 end if consecutive and
both stopped, or if consecutive and both playing with identical epoch,
run, map revision, coordinate system, cycle revision, lap, shift, part
and actual advance, and the exact first phase equals the prior affine
evaluation at its exclusive end. Compare integer codes. Ignore configured
rate, bound and cut label ranges. Compare the complete address at the
join including sample presence, sample number and grid exactness. A
different anchor prevents extension even within one run. Extend only
when every condition holds. Otherwise insert. Only insertion
on full evicts exactly the oldest, advancing the retained lower bound.
Return the complete extended or inserted entry and any evicted extent.
No splitting after append. For a boundary
inside a block, append its pieces in order before lookup. Each append
is O(1) in capacity. Report evicted extent so the caller can detect
inadequate coverage. Capacity counts stretches, never seconds.

Lookup checks epoch, then frame. Below oldest retained returns Gone,
at or beyond next output returns NotYet. Empty uses the initial frame
as both limits. Otherwise binary search logical starts for the last
start at or before the frame, at most floor(log2(count))+1 probes.
Use overflow-safe physical indexing. Return Stopped or the actual
unwrapped phase and arrangement codes evaluated by 0026 at that frame,
lap identity, shift, actual advance, run, map revision key, coordinate
system, part label, exact entry extent [first,end) and any sample anchor
provenance. No map input. Only an optional separate 0007 projection by
the caller can be unavailable when the revision is absent.
At a shared endpoint only the right entry owns the frame. A wrap frame
belongs to the new lap. Never return an exclusive-end position. No guess,
heap growth, implicit compensation, resume update or event traversal.

## Evidence before adoption

A separate author compares every frame to a flat output ledger. Vary cuts,
cycles, holds, part changes, map revisions, restarts and stopped runs.
Test empty, capacity one, every wrap offset, full-ring split at a part
boundary, stale epoch, absent map, maximum frame and failed appends.
Require identical retained extent and values at fills of 16 and 1,024
frames, including two seconds stopped. Kill unconditional insertion,
extension across part or lap, rounded continuity, wrong grid, stale
epoch acceptance, left-owned wrap and oldest-entry extrapolation.
Budget 2.5 and 4.5 seconds at 144, 360 and 1,200 rate stretches/s
plus wrap and control boundaries. At 1,200/s the longer horizon already
needs 5,400 entries before wraps. A one-frame loop can need one entry
per frame. Give no duration guarantee without a density bound. Measure
bytes per slot and total for 1,024 and 4,096, worst retained duration
under consumer cut bounds, append and lookup excluding optional sample projection on
native x64 and ARM64. Size from required lookback and maximum cuts.
Replace both old histories together after downstream comparison. Reopen
if a caller requires late boundary insertion or concurrent readers.
