# 0004 · Stereo slices and the fractional cutoff

The [clip benchmark](../../examples/reader_bench.rs) showed a repeatable
cost for runtime channel indexing at long fractional
rates. At 3.95× the reader also narrowly misses the 128-tap threshold
from [0003](0003-fractional-distances.md). This decision supersedes its
cutoff only.

Allow a slice of stereo pairs to implement `Frames` directly. This lets
the compiler see the channel count and frame bounds. A channel test on
every sample of a dynamic source would also affect multichannel callers.
Avoid an extra wrapper or copying samples. Existing callers can keep
`Interleaved`. For known stereo use `data.as_chunks::<2>().0`, which
excludes the same trailing partial frame. Keep zero extension and reject
invalid channels and frame indices before indexing.

Batch every complete group on the fractional path. A 64-tap cutoff
improved 3.95× but left 1.95× above budget. Removing it also reduced
dynamic stereo clip time for 48000 / 44100. The median reduction across
three series of six trials was 11% on Windows and 26.5% on Linux compared
with the 64-tap build.
Keep the groups of eight, literal tail, fixed strides, table, storage and
source order of 0003. Compare 32 through 144 taps with literal evaluation.
Reopen for changed bounds, regressions on short reads or mixed results
on other architectures. No new dependencies or target assumptions.
