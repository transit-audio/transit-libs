# 0001 · Caller-owned sinc tables

Transit initializes two boxed slices, optionally through a process-wide
OnceLock. A first read must never trigger allocation or wait for another
thread. A baked table would also require a separate generation and validation
path. Let the caller choose storage and initialize it before processing.

Prepare two arrays of 8,193 f32 entries each in place. Return a read-only
borrow of both. Every slot must be written, including the last zero delta.
The caller supplies 65,544 bytes and controls placement and disposal.
Avoid a large stack temporary on small devices. A host may cache the view
or share it across streams. The library requires neither std nor alloc.

Preserve the [source algorithm](https://github.com/transit-audio/transit/blob/bb7ccf56619dc34f5ad1c6dfa6c91591b1712aed/crates/resample/src/read.rs)
and the [numerical contract](../../../../docs/architecture/numerics.md).
Keep 16 crossings per side, 512 phases, 60 series terms, double precision
kernel generation, explicit integer zeros and single precision deltas.
Interpolate and sum in ascending frame order in f32 without fusion.
For rates above one divide distance by rate and scale after accumulation.
No clipping, transport state, rate smoothing or boundary remapping.

Replace shared construction with prepared storage. Check both tables and
sample bits against a captured reader, streaming partitions against whole
reads, and allocations and frees on accepted and rejected paths. Preserve
the source passband and alias measurements. Reopen for changes to storage,
arithmetic, rate domain, dispatch, acceptance limits or streaming state.
