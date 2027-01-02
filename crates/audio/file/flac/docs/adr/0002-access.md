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

## Provenance and qualification

An isolated author used the algorithm prose in
[RFC 1321](https://www.rfc-editor.org/rfc/rfc1321.txt) without the
reference implementation. The pinned text has SHA-256
284a79d148400d9cd2a423211d1103b5cef0fb9256a4cbe6d7ebe5197c3149dd.
[RFC 6151](https://www.rfc-editor.org/rfc/rfc6151.txt) describes the
security limitations. Its text has SHA-256
4e5599d99a0d335560c0a47a959e91469ee47d49edcd224aa2b7b0b0a6b8588d.
Use the XML pin in the reader contract for the FLAC format. Preserve
the same procedural isolation for reader changes and synthetic tests.

Independently check the 64 literal words, length arithmetic, byte order,
message splits and reference digests. Keep external examples and tools
outside the package. The runnable mono example uses independently
constructed samples, a constant block and its expected checksum.
Distinguish interpreted big-endian tests from native execution.

## Diagnostic amendment before adoption

A refusal that names only a budget cannot tell the caller which limit
to raise. Keep the rule string and add a typed counter. Make Fault
non-exhaustive before first adoption. Match fields with a rest pattern
and read returned faults instead of constructing them. This affects
struct literals on development revisions. Avoid encoding counter
identities in the observed sample properties.

A payload slice alone cannot locate its first byte. Pass the inspection
span together with the unthinned payload and check its length and extent.
Keep physical positions through index thinning and delayed target checks.
Test nonzero table offsets and single-counter exhaustion. Reopen if an
additional resource class or different source representation is needed.

## Seek evidence amendment before adoption

Local candidates can be valid frames embedded in a different valid frame.
A post-delivery label cannot prevent committing those samples. Add
`Cursor::read_anchored` with the same parameters as `read`. For a new
position require a nonempty prepared index from verification of the same
source. For continuation require an anchored cursor. Refuse insufficient
evidence with `S.Unanchored` before I/O or output. Preserve ordinary reads
and existing revision, resource and rollback checks. A fresh cursor can
read forward from the origin. Do not promote a verified file's unrelated
local landing. No automatic full scan or fallback.

Validate the governing point once during an origin walk. A matched point
remains satisfied while later frames establish numbering. Keep gap
classification with the caller. A sparse table can cost more requests
than search. Switching silently changes both cost and evidence. Test both
numbering forms, forged points, local continuations and budget exhaustion.
Reopen if consumers need indexed gap search or stronger source identity.

## Origin gap cost correction before adoption

Matching the governing point during the initial walk settles its validity.
It does not put an ordinary read into table traversal. Disabling search
at that point turned a single origin entry into a linear walk for every
far seek. A reviewed workload rose from 129 to 19,294 worst-case requests.

Retire the matched entry and keep the same bounded search available as
without a table. A probe gives local evidence. Callers requiring sequential
agreement must use the anchored entry point, which still forbids probes.
A jump to a later table point still walks the gap. Test the ordinary
origin case against the no-table request count and route, and retain the
dense and sparse boundary checks. Reopen if another strategy reduces
request cost without weakening evidence or hiding table errors.

[Native output](0003-writer.md) reuses this checksum and packing contract.
