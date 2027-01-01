# 0002 · Sample-addressed access and complete verification

Extend [the frame contract](0001-contract.md) under [0032](../../../../../../docs/adr/0032-flac-verification.md).
Retain the caller's immutable source revision, extent and audio origin.
A source change invalidates all cached facts. Caller-owned scratch,
request limits and resumable reads allow independent stream positions
without tying the library to a filesystem or scheduler.

Use a loaded table, a prepared index or bounded search. Validate all
table entries before thinning and check every real target on a full
verification pass with the original table. A broken point is an error.
The caller can explicitly retry without the table. A search jump
establishes local frame checks only. Traversal from a verified anchor
can retain chain evidence. Neither replaces verification. Avoid linear
rescans on every seek and compulsory full-file indexing at open.

Charge requests on issue, including failed reads. Bound compressed work
and expanded sample storage separately. Stage exact-length output until
success. An abandoned request or refusal cannot change the prior cursor
or caller output. Earlier calls stay committed.

Count parses frames without claiming integrity of the audio digest.
Only verification compares the declared MD5 with the digest of interleaved
signed codes, sign-extended to whole little-endian bytes. An all-zero
declaration is absent. A mismatch at byte 26 leaves zero digest-verified
samples, even after all frame checks passed. This legacy format check
provides no security guarantee.

Keep existing APIs. Test short tails, unknown length, failed reads,
table faults, exact word recovery and digest presence independently.
Reconsider if callers need different evidence or storage bounds.
