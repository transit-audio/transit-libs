# 0006 One state machine for two research destinations

The [initial experiment](0005-planar-trial.md) duplicated window progress.
Retain that revision as the planar control and the original raw reader
as the compatibility control. This research branch tests a private
destination chosen at entry. Only the reader charges windows, keeps
partial frames, records padding findings and advances the cursor.

Apply the [prefix rule](0002-contiguous.md) to whole signed 16, 24 and
32-bit planar transfers in both byte orders. Keep the raw fast paths
and incremental padded validation. Probe charges before a bulk commit.
On refusal use the incremental path from the original state. A destination
cannot report short writes, fail or mutate reader state. Preserve the
signed scaling rule and external buffers. Do not expose a destination
trait or add a second application callback.

A runtime callback adds a dispatch point per frame. A staged block adds
temporary storage and memory traffic. Static specialization risks code
growth and changes to neighboring loops. Require the original raw tests,
independent planar expectations, rejection-prefix and large controls,
then compare both paths and duplicate controls on every supported host.
Reopen for any mismatch or reproducible regression. No migration,
release or production approval follows from this trial.
