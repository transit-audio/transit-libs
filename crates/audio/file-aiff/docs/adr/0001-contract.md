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
