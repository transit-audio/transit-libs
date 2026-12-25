# 0002 · Contiguous frame reads

The [reader contract](0001-contract.md) requires one frame of caller
scratch for split input. Staging every frame also charges each fragment
separately and repeats the encoding choice for every word. On Windows,
the original stereo reader took more than a millisecond per 65,536
frames at the median for both 24-bit AIFF and binary32 AIFF-C.

Select the decoder once per window for big-endian signed 24-bit and
binary32. Neither encoding has unused low bits. Complete a staged frame
first. Bound the remaining whole frames by input, destination and declared
frames. Probe the work and inspection limits on a copy. Commit the charges
only if the entire prefix fits. Otherwise run the incremental decoder
from the same position. This preserves the first denied fragment, prior
charges, progress and untouched destination suffix. Retain the last
complete frame in scratch before staging any partial suffix.

Other formats still use the incremental decoder. A first experiment
probed every format and slowed one-frame reads of several other formats
by 15–18% at the median. Dispatch before that work. In the general
decoder assemble each word most significant byte first, reversing the
iteration order for little-endian input. Before each shift the accumulator
holds at most seven bytes. Shifting by eight and inserting the next byte
therefore loses no bits, including for binary64. Sign extension and
unused-bit handling stay unchanged. A typed destination
would also affect callers and requires a separate decision. No new API,
allocation, target feature or migration is needed here.

Check split points and byte and work limits independently for each
request schedule. Every window costs one work unit. Changing the number
of calls can change the remaining budget even at the same byte position.
Compare equal output and measure planar conversion separately with the
[playback example](../../examples/playback.rs). Reopen for other measured
hot formats, a change in accounting, or a reproducible regression.

[0004](0004-full-width.md) extends this decision to five more encodings.
