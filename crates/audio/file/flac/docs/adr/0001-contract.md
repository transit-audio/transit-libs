# 0001 · Native FLAC reader core

[Access and verification](0002-access.md) extends this core.

## Scope

Native files have a marker and first STREAMINFO block. Reject foreign
wrappers and trailing bytes. The caller can present a recognized wrapper's
native subrange. The format carries signed 4–32 bit codes in 1–8 channels
at 1–1,048,575 Hz. This profile requires uniform audio parameters even
where the format permits changes. Preserve channel order. No assignment
of speaker roles, conversion to float or normalization is implicit.

A prefix probe reads 42 bytes. Inspection checks block extents from
headers. Neither establishes payload integrity. Validate metadata
separately. Decode a bounded byte span into caller-owned integer planes
using separate scratch. Each successful call commits one coded frame.
Errors do not modify the destination or advance the committed prefix.
Use a larger span at the same position after a short input request.
Physical truncation differs from exhaustion of a work or storage budget.
For an all-or-nothing operation, stage results until the required checks
have succeeded. A frame CRC does not establish whole-stream integrity.

## Blocking and arithmetic

A block contains 16–65,535 samples per channel except for a possibly
shorter final block. A missing total is unknown. A stream ending on a
frame boundary with no declared length does not prove finalization.

Fixed blocking uses consecutive ordinals. Variable blocking uses the
first sample position. Preserve two observations for interoperability.

- For unequal bounds and a fixed flag, the second number can identify
  historical variable coding. Accept it only when it equals the first
  block length. An ordinal of one retains fixed coding.
- With equal bounds and a variable flag, require sample numbering and
  the nominal block size except for a legal final block.

Resolve once. Never switch strategy to get past a bad frame. Require
unchanged flags and exact continuity thereafter. Pin both observations
and contradictory later numbers. Reopen for any new compatibility rule.

Widen the stereo side channel before removing wasted bits. Restore the
zero low bits before stereo reconstruction. Range-check each predicted
sample before admitting it to history. Magnitudes are at most 2^32,
including side samples. Even 32 coefficients of magnitude 2^14 sum in
absolute product magnitude to at most 2^51. An arithmetic right shift
and a legal signed residual fit in i64. Check the final channel range.
Never clamp or round reconstructed codes. Bound every unary run, reject
forbidden residuals and require exact partition sizes.

## Evidence and provenance

Use [RFC 9639](https://www.rfc-editor.org/rfc/rfc9639.html), December
2024, including Appendices A and B. The XML SHA-256 is
e2276a7c7039dbb4fb4ac03889b404da28d11f0ace1c2c059b778a7d665e5cc5.
Apply [erratum 8256](https://www.rfc-editor.org/errata/eid8256) and
[erratum 8810](https://www.rfc-editor.org/errata/eid8810).

Use separate instructed author sessions for the decoder and the
synthetic test oracle. Audit logged commands and file access before
integrating either output. This separation is procedural. Keep external
vectors, reference executables and specification bytes out of packages.
Compare decoded integer words in separate qualification, including
non-byte-aligned depths. No comparison requires matching compressed bytes.
Reopen for an expanded profile, altered memory or error guarantees, or
new evidence about an input.

## Declared frame sizes

A nonzero byte bound is a limit on each frame. Reject an inverted
pair in the header or a frame outside either limit before commitment.
A conservative declaration is common in independently encoded files.
Report the actual extrema and whether the declarations are conservative
after completion. Requiring equality would reject intact audio, including
older variable-block files. Unknown fields do not imply a discrepancy.

## Short frames with trailing bytes

If a short frame passes its CRC but cannot be final under the supplied
extent, preserve the block diagnostic and expose the exclusive frame end.
The caller can examine at most three bytes there to recognize a terminal
128-byte TAG. Never search for a tag inside unvalidated audio or shrink
the extent automatically. The caller must decide whether to supply a
native subrange and repeat all required checks. The frame end alone
proves neither a complete stream nor a tag. Existing callers retain
their previous refusal and position. Test short tails with tags and junk.
Reopen if a caller needs automatic wrapper handling.
