# 0034 · Explicit recovery after a refused audio append

Amend [AIFF](0021-aiff.md) and [FLAC output](0033-flac-output.md).
After four accepted frames and four refused frames, an ordinary finish
could previously return success and a readable four-frame file.
A final length check alone depends on every caller remembering it.
Make an unresolved submission block ordinary completion.

## Contract

On the first pre-write append refusal in an open writer remember its
diagnostic and accepted length. No borrowed sample data or heap storage.
An ordinary append or finish repeats that cause without validation,
writes or further charges. Preserve the existing charge for work already
performed and the reservation to close the accepted prefix.

Use `retry_append(offset, ...)` with the same arguments as append
after the offset. Require an outstanding refusal and the current
accepted frame offset per channel. A separate call keeps intent visible
at the recovery site. A mode argument on every normal submission would
let a general append loop inadvertently opt into recovery.
Charge each actual retry as a new attempt. Return its own error on
failure but keep the first cause for blocked calls. Only successful
nonempty resubmission clears the hold. A smaller corrected block can
start a split retry. The caller must track any unsubmitted remainder.

Ordinary finish still returns the original report on success.
`finish_prefix` explicitly salvages accepted audio and returns a
distinct prefix report. Never infer completeness from readable bytes.
A terminal sink failure takes precedence over recovery and forbids
both finishes. No change to successful encoding, ceilings or I/O order.

## Migration and qualification

Replace implicit retry loops and intentional prefix finalization.
An application must check the intended length independently because
the writer cannot detect missing calls or substitutions. See the
[AIFF](../../crates/audio/file/aiff/docs/adr/0006-recovery.md) and
[FLAC](../../crates/audio/file/flac/docs/adr/0004-recovery.md) rules.

Check unchanged successful fixture bytes, blocked calls, repeated
refusals, corrected and split retries, empty and nonempty prefixes,
reserve exhaustion, tail writes and terminal sink faults. Reopen if
a consumer needs atomic replacement or grouping across submissions.
