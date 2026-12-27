# 0005 · Signed meter and change frames

Moving counters need the containing beat. Editing a placed event may
need the nearest tick instead. A single rounded position cannot answer
both questions. Extend the [integer contract](0001-contract.md) with
optional meter data. Own the prepared map and sparse signatures together
so a lookup or walk cannot mix revisions. Keep tempo-only use unchanged.
The application pins and retires revisions and restarts after a locate.

Tick zero starts bar 1. Extend the first signature backwards by floor
division. A denominator note spans 3840 divided by its denominator in
whole ticks. Accept powers of two through 64 and 1 to 64 beats per bar.
Require ordered changes on prior bar boundaries. Reject an off-bar row
with its index, requested tick and preceding bar start. Never move it.

Use the floor inverse tick for membership and the nearest inverse tick
for display rounding. Resolve the signature at the selected tick. Invert
each valid coordinate exactly. Preserve coordinates even when projecting
the bar start would exceed the domain. At 44,101 Hz and 180 BPM tick 960
places at frame 14,700 but takes effect at 14,701. Nearest recovers a
placed tick when every traversed slope exceeds one frame per tick.
Keep the authored tick when that condition cannot be guaranteed.

Seed both source indices at the inclusive start. Merge only interior
eligible changes, including repeated values. At most two tempo rows and
one signature can start per frame because the minimum spacing is half
a frame per tick and the shortest bar is 60 ticks. Two searches then
constant work per output suffice. No callback allocation or locks.

Use [explicit preparation limits](0004-policy.md) and separate pinned
storage from the additional table. Poll before allocation and between
rows. Require independent signed and inverse checks, partition invariance,
failure accounting and native allocation checks before landing. Reopen
if resolution, tempo bounds, supported signatures or alignment change.

## Evidence

Separate authors worked from the behavioral specification and public
declarations. The [independent tests](../../tests/meter.rs) compare the
grid with integer reference calculations. They include a change from
1/4 to 4/4 at tick 960 and a collision of two tempo starts with one
meter start. The [allocation probe](../../../../../tools/tempo-study/meter.rs)
checks preparation and runtime calls separately. Run it with
`python tools/tempo-study/run.py --production` from the repository root.
