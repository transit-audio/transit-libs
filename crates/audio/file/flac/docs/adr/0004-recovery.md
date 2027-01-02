# 0004 · Explicit append recovery

Supersede the ordinary retry and prefix completion rules in
[0003](0003-writer.md) under the [shared decision](../../../../../../docs/adr/0034-writer-recovery.md).
Preserve the existing resource and encoding rules.

FLAC uses `samples()` (u64 per channel) as the retry offset.
Wrong offset, missing refusal or empty retry returns `W.State`.
Only the configured number of planes, all empty, counts as empty.
An invalid count always holds on refusal, even with empty planes.
This avoids scanning an arbitrary number of descriptors. Valid shapes
have at most eight planes.
Keep the first fault and associated limit. Before returning a nonempty
append operation, arm a `W.Unfinished` hold if none exists. Only
`WriteStep::Done` commits recovery. Dropping or forgetting an unstarted
operation leaves the hold. A failed or abandoned outstanding write
still poisons the writer. An ordinary empty append remains a no-op
only when unblocked. `finish_prefix` drains the pending tail into
`Prefix { summary }`. An empty prefix still returns `W.Empty`.
