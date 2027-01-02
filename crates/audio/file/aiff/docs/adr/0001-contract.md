# 0001 · Interchange contract and provenance

Import needs file structure before allocating audio buffers. Export needs
an answer about capacity before writing a block. A whole-file decoder or
a normalized floating stream cannot provide both guarantees. Keep the
byte interface independent of devices, filesystems and application clocks.

## Inspection and frame access

Supply ranges at the requested offsets. A known length permits skipping
sample bodies and optional chunks. A sequential caller must account for
all bytes and arrange replay for audio passed during inspection. Preserve
the FORM endpoint separately from trailing storage. Reject duplicate
structural chunks, invalid child extents and missing required fields.
Distinguish incomplete input, confirmed truncation and unsupported formats.
An empty sound may omit SSND. Neither offsets nor alignment count as frames.

Keep the original rate bytes. For a positive normal extended value with
biased exponent E and explicit significand M, Hz equals M × 2^(E − 16446).
The integral view distinguishes fractional values from overflow without
rounding. Write positive integral Hz through the unsigned 32-bit maximum.

Preserve channel order without assigning speakers. Read signed 1–32 bit
codes left justified in whole bytes. AIFF and AIFC NONE are big endian.
AIFC sowt is little endian. Warn at the first nonzero unused bit or reject
before returning the affected frame. Preserve fl32 and fl64 floating words
including NaN payloads. Match identifiers exactly. Synthetic tests also
exercise twos, FL32 and FL64. Each still needs external producer and
reader evidence before a support claim.

## Export and limits

Accept signed 16, 24 or 32-bit AIFF and finite fl32 AIFF-C. Reject values
outside the chosen width. Callers own quantization, dither and metadata.
Begin on an empty seekable sink. Ask whether one additional block fits,
append complete frames and finish once. A short write or sink error may
leave partial bytes. Keep that destination out of circulation.

Choose a length ceiling of 2,147,483,647 or 4,294,967,295 for FORM and
each child. Include the final pad when checking FORM. Frame count remains
unsigned. Supply separate resource limits to each session. Inspect usage
even on failure. Refusal preserves accepted frames while validation costs
remain charged. The work budget accounts for a pending pad even when a
successful append cancels it. Otherwise a rejected block could strand
the previous prefix one unit short of completion.

## Sources and audit

The reviewed profile used field definitions from Apple AIFF 1.3
(January 4, 1989) and the Apple AIFF-C external draft (August 26, 1991).
The McGill MMSP AIFF overview (September 20, 2017) supplied secondary
identifier context. The Oracle Numerical Computation Guide chapter on
IEEE arithmetic supplied extended-number semantics. No source examples,
application code, inherited fixtures or third-party implementations were
provided to the authors.

Separate sessions received the same frozen requirements. The profile
SHA-256 was `c1a9f8176b7889081f1dec9844630034a700ecb5cee0bedf076efa0e1d657125`.
Reviewers exposed to existing code authored neither library nor fixtures.
The qualification author created synthetic expectations before receiving
public declarations for integration. A synthetic probe verified command
capture. We checked initial context, commands, working directories,
results and output bytes. This was instruction and transcript review on
a shared host. It provides no operating-system record of implicit reads.

Run `cargo test --test pins` to generate cases in memory from
[the independent oracle](../../tests/oracle/mod.rs). The tests include
sparse virtual files, split reads, exact words, capacity limits, mutations
and interrupted writes. Native qualification, independent interoperability
and consumer cost checks precede adoption. Reopen for wider profiles,
allocation, metadata retention or changes to the work model.

## Interchange results

At `bc6153c` an independent test author supplied a temporary adapter
and structural variants. The same input and output review covered these
additional sessions. External files went only to the built adapter.
SoundFile 0.14.0 with libsndfile 1.2.2 ran outside the workspace on
Windows x64. Each original file contained one 48 kHz channel with three
samples of −0.5, zero and +0.25. The checks compared raw integer codes
and floating-point bits on import, and rate, count and values on export.

| Direction | Observed result |
| --- | --- |
| Import AIFF | Signed 16, 24 and 32 bits matched |
| Import AIFF-C | 16-bit `twos` and `sowt`, `FL32` and `FL64` matched |
| Import AIFF-C | `in24`, `42n1`, `in32` and `23ni` returned unsupported encoding |
| Export | All three integer widths and `fl32` with an empty compression name matched |

The 24-bit writer emitted a 17-byte SSND followed by one pad byte.
The external writer counted 18 bytes inside SSND. Both readers returned
three frames for either layout.

Thirteen synthetic changes tested structural boundaries separately.
Both readers refused short and long AIFF COMM and accepted a nonzero
pad, valid nonempty description and trailing storage. Only this reader
refused both missing-pad variants, short and long FORM extents, a
description overrun and missing or incorrect FVER. With a fourth whole
frame in SSND and three declared by COMM, libsndfile returned four.
This reader stops at three. Keep surplus storage distinct from audio.
These results cover only the listed files and tool versions.

[0003](0003-block-accounting.md) amends writer validation and retry charges.

[0004](0004-integer-tags.md) extends the original import profile for two integer identifiers. The results above describe the earlier revision.

[0007](0007-revision.md) requires revision evidence throughout inspection and access.
