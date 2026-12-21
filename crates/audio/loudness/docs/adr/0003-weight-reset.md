# 0003 · Reset with replacement energy weights

[0001](0001-contract.md) requires a new measurement when the channel
layout changes. A live caller can pad a fixed capacity with zero weights,
but the previous API required constructing a second meter to change them.
A 16-channel meter occupies 29,048 bytes on the measured x86-64 target.
Reconstructing it in a callback offers no guarantee against a large move.

Add `reset_with_weights(&mut self, weights: [f32; N]) -> bool`. Validate
with the same predicate as construction before writing any field. Return
false on rejection. Return true after replacing the weights and clearing
all measurement state through the existing reset, even for equal weights.
The rate and capacity stay fixed. All subsequent observations must match
fresh construction, including after saturation. Ordinary reset retains
its weights. No arithmetic, layout or dependency change is needed.

A setter that retained history would mix incompatible measurements.
Storing multiple meters duplicates the histogram. A runtime layout type
would couple the library to host policy. Callers detect layout changes,
supply the weights and reset their own filters. Existing callers need no
migration. Construct a new meter off-thread for a rate or capacity change.

Validation examines at most N weights. Success copies N weights, clears
N sums, four step energies, three counters and 1,800 histogram bins.
There is no allocation or history-dependent traversal. Measure transition
cost separately from steady processing. Check allocation counts outside
the package with the existing workspace test instrumentation. Compare
successful transitions against fresh meters and rejected transitions
against uninterrupted controls. Inspect inaccessible saturation state
in unit tests. Revisit if a measured callback budget cannot accommodate
the bounded clear or a caller needs a different capacity.
