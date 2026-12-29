# 0003 · Optional normalized amplitude pass

Extend [0001](0001-contract.md) independently of integer encoding.
Consumers of floating samples also need the range [-1, 1] and
per-channel totals. Fusing this with every encoder would change the sign
saturation of infinities and impose accounting on callers that do not use it.

Validate the magnitude threshold, channel count, report length and whole
frame shape before writing. Return the number of frames per channel.
Use caller-owned buffers and overwrite each report, even on empty success.
No allocation, state across calls, layout conversion or channel routing.

Classify signless words before changing any sample. Map every nonfinite to
positive zero and increment only nonfinite. A floating-point clamp alone
sends infinities to their signed rails and leaves NaNs in the buffer. On finite samples count strict
excess over the supplied finite nonnegative threshold, treating -0 as +0.
Clip strictly outside [-1, 1] preserving sign. Preserve all other finite bits.
Count exact rails after clipping. Changed = nonfinite + clipped. Original
exact rails = at_rail - clipped. At unity over_limit = clipped. A comparison
that also counts nonfinite values uses nonfinite + over_limit. Infinities
are zeroed here even though integer encoding alone saturates them.

Each counter is bounded by the channel length. Callers choose how to combine
blocks and handle refusals. Totals cannot identify event positions. Inspect
the original samples first if needed. Existing calls require no migration.
Test bit patterns, shape refusal, layouts and partitions against an independent
predicate. Require consumer timing before adoption. Revisit if formats require
different ranges or if another statistic has a demonstrated consumer.

## Names before first adoption

Use SanitizeCounts and SanitizeError instead of Counts and BoundaryError.
The old names lose context at the call site. Use Default to construct the
non-exhaustive counts so that future reports can add fields. The two
function signatures otherwise stay unchanged. Retaining aliases would
duplicate an unpublished API. Check all examples, layouts and validation
failures. Reopen if a different reporting contract is needed.
