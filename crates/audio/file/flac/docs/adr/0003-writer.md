# 0003 · Lossless native output

Implement the [workspace decision](../../../../../../docs/adr/0033-flac-output.md)
under the [reader](0001-contract.md) and [integrity](0002-access.md)
decisions. Preserve all signed codes in 16, 20, 24 or 32 bits at
1 to 1,048,575 Hz in one to eight channels. No floating-point round
trip, clipping, gain changes or dither. Reject samples outside that
range. Duration is one through 2^36 − 1 samples per channel.

## Frame and table construction

Use fixed 4,096-sample blocks. The last can be shorter, even for a
one-frame file. Both nominal STREAMINFO block lengths remain 4,096.
At close, record the **exact observed minimum and maximum encoded
frame lengths** including header and CRC. A reader accepting conservative
bounds does not justify emitting them. Compare final lengths against
a separate traversal. Verify the audio MD5 over original interleaved
signed PCM, including sign extension for 20-bit words.

Fast uses independent channels, constant or verbatim coding, and fixed
predictors of order 0 through 2 without partition splits. Balanced adds
orders 3 and 4, legal partition orders through 8 and stereo decorrelation.
For each admissible predictor compare both Rice methods including the
signaling cost. Exclude unrepresentable residuals. Do not emit LPC,
escape partitions or wasted-bit coding. They remain reader capabilities.
The independent verbatim option bounds output even when no predictor
helps. Use wide integer intermediates. Score subframes by bits and
frames with byte alignment. Resolve ties by ascending assignment,
subframe type, residual method, partition order and Rice parameters.
Do not generate trial bitstreams for rejected candidates.

Choose the first matching standard block code or an explicit length.
For rates use a matching table entry, then integral kHz, Hz or tens of
Hz if representable, then inherit from STREAMINFO. Always encode depth
explicitly. Report streamable subset eligibility separately.

Reserve 1 through 932,067 seek points, normally 4,096. Start at block
zero with a stride of ceil(rate / 4,096) blocks. When full at a due
point, retain even-indexed entries, double the stride and reconsider
the current ordinal. Even one slot retains zero. Never refuse audio
for lack of another point. Report the final spacing, number of points,
thinning count and tail gap. The resulting grid must be independent of
the caller's append sizes.

## Metadata and channel identity

Write STREAMINFO, the reserved seek table and a bounded Vorbis comment.
The caller can supply the vendor. Default to the unversioned package
name. Preserve field order and duplicates. Reserve the channel mask
field for a single explicit declaration.

Apply RFC 9639 section 8.6.2. Until all comments have been examined,
the override is unknown. After checking, distinguish absent, explicit
zero and a nonzero mask. Absence leaves the default FLAC ordering.
Zero identifies no speakers. Nonzero bits 0 through 17 identify the
leading channels in ascending bit order. Fewer bits than channels are
valid. Leave remaining planes unassigned. Never reorder or drop planes.
The caller supplies the declared order and decides how to render it.

Accept either case for the key, prefix and hexadecimal digits, including
leading zeros. Require at least one digit after the prefix. Refuse
unknown bits, excess set bits, invalid syntax or conflicting numeric
values during interpretation. Check every field even if iteration has already begun. Preserve the original tags. Identical
repetitions agree on input. Emit at most one explicit override and
report such output conservatively outside the streamable subset.

## State and failure

After a successful open, the sink has a native header with unknown
total, frame byte bounds and digest, plus placeholder points. Before
close-time patching each acknowledged audio write extends it by a
complete frame. A pending tail is in caller storage only. Refusal
before issuing a write accepts no new samples and reserves the ability
to finish prior input. Charge rejected examinations. Do not assume
partial physical writes are atomic. A failed write or an abandoned
outstanding write poisons the writer.

Finish flushes any short tail, then patches the real points, byte
extrema, checksum and total last. No automatic close, extra append or
implicit truncation. Empty close fails. No atomicity guarantee applies
during rewriting. A caller must track completion independently, for
example by keeping a staging file until successful close.

## Evidence and reopening

Separate author and test sessions used the functional packet, the pinned
RFC 9639 and their own files. Review of their command logs before
integration found no access outside those inputs. Isolation was by
instruction and audit. The file fingerprints pin eight synthetic streams
after independent decoding and checksum verification with FLAC 1.5.0. Keep external test data
and tools private. Require exact comparison against an independent
decoder, including high depths and odd rates. Check interrupted writes,
torn patches, bounds, deterministic selection and partition invariance.
Reopen before new predictors, unseekable output, changes in bitstream
selection or different completion guarantees.

[0004](0004-recovery.md) supersedes implicit retry and ordinary prefix completion.
