# 0006 · Explicit append recovery

Supersede the ordinary retry and prefix completion rules in
[0003](0003-block-accounting.md) under the [shared decision](../../../../../../docs/adr/0034-writer-recovery.md).
Preserve the existing resource and encoding rules.

AIFF uses `accepted()` (u32 frames) as the retry offset.
A wrong offset or absent refusal returns `WriteError::Retry`.
Nonzero declared frames or a nonempty sample slice count as audio,
even if the two disagree. A refused retry without an earlier refusal
therefore blocks completion when it carries audio.
An empty retry fails the existing shape check. A fit query remains
read-only. `finish_prefix` returns `Prefix { size }` including the pad
and accepts an empty prefix. A failed or short sink write closes the
writer. Exhaustive matches need to handle the new error.
