# 0035 · WAVE output and process-failure recovery

Accepted for plain writer implementation. This extends [WAVE inspection](0025-wav.md).
Existing reader behavior, dependencies, target support and pins stay
unchanged. Review the plain writer first and process-failure recovery
separately. Neither is available from this decision alone.

## Why two operations

An exporter may know the final length. A recorder cannot predict it.
Both need exact samples and bounded memory. A writer that patches sizes
periodically can leave stale counts or a partly changed header. A valid
short file can also be the result of a failed export. Reserve room for
large sizes once and keep recording progress separately. A compact
header saves 36 bytes but cannot grow in place.

The library plans and encodes positioned writes into caller storage.
The caller owns the sink, exclusive access, temporary files, completion
of each transfer, installation and recovery storage. No filesystem,
scheduler, background work, heap allocation or new dependency. A plain
writer makes no recovery promise. Select process-failure recovery through
a distinct constructor or type. Never substitute one for the other.

## Output profile

Accept one to eight equal-length planes in file order. Eight covers
7.1 and bounds the interleaved frame at 32 bytes. Use full-width signed
PCM16, PCM24 in signed 32-bit input, PCM32 or IEEE binary32. Emit exact
little-endian codes. Refuse PCM24 outside −8,388,608 through 8,388,607.
Both modes preserve every float bit including negative zero, infinities
and NaN payloads. Recovery checks the bytes regardless of sample value.
Quantization, dither, gain, routing and sanitization belong
upstream. No application chunks, cues, loops, broadcast metadata, BW64
or preview. Keep existing writers for consumers requiring those features.

Use classic PCM tag 1 with a 16-byte format payload only for PCM16
mono or stereo without an explicit mask. Otherwise use extensible tag
65534, 40-byte payload, extension size 22, valid width equal to storage
width and the PCM or IEEE float subtype. Encode an absent mask as zero
in extensible output. An explicit zero still selects extensible.
Allow bits 0 through 17 and no more set bits than channels.
Assigned channels come first in ascending bit order, followed by
unassigned channels. Do not permute samples or infer positions.

Start at zero with RIFF/WAVE. Reserve bytes [12,48) as JUNK with
28 zero payload bytes. Place fmt at 48, then for float only a fact
chunk with four payload bytes, then a single terminal data chunk.
The audio start H is 80 for classic, 104 for extensible integer and
116 for float. Require a positive integer sample rate in Hz and a
representable u32 byte rate. With stride S in bytes and f frames,
compute in checked widened arithmetic before narrowing or writing.

- B = f × S is data size. E = H + B is exclusive audio end.
- W = E + (B mod 2) includes a single zero pad only at finish when odd.
- Check W against u64, caller and sink limits. RIFF stores W − 8
  and B. Float fact stores f. Reserve 0xffffffff for escape.
- If any required literal reaches that marker, require RF64 or refuse
  before accepting the input. At finalization write RF64, both size
  markers and ds64 in the reservation. Its 28-byte payload contains
  u64 W − 8, B and f at offsets 20, 28 and 36, then u32 zero at 44.
  Float fact uses the marker when f reaches it. Never move audio.

For a declared frame count preflight the final layout at open and
reject excess frames before writing. Require an exact match for ordinary
finish. If too few frames arrived, leave the writer open for more. An
explicit prefix close uses the actual count and a distinct report.
For both declared and unknown lengths write the zero-frame RIFF
template at open. Recheck on each append. Promote only at finish.
Write the pad if needed, then ds64 if promoting, then the data size,
then fact count for float, then bytes [0,8) in one last request.
A valid zero-frame file is permitted. Remove any stale trailer before
installation. The writer reports W. The caller must enforce that
length, never truncating below W. Open emits one header request.
Each nonempty submission emits one contiguous payload request from
caller scratch. Each listed finish field or chunk is one request.

## Refusals and sink failures

Route append and retry through one admission path. Exactly one place
arms the hold for every rejected audio submission and only the complete
commit clears it. Use frame offsets by name or type. Each append or
retry commits the whole supplied block or leaves the accepted offset
unchanged and preserves any existing hold. Partial sink bytes may remain.

Validate state and shape, reserve capacity and work, then check sample
values before the first payload request. Report the first bad absolute
frame and channel in frame-major order. Bound frames per call, cumulative
frames, span, examined samples, work, requests and bytes. Charge examined
work even on rejection. Charge each sample once for every encoding
when packing, including those without range checks. A full scan
charges the entire block. Preserve
the budget to finish the accepted prefix, including padding and patches.

Every refused append or retry carrying audio holds the first error.
Only a valid channel count with every plane empty is empty. Empty calls
never create or clear a hold. Ordinary append and finish repeat a held
cause without further validation, charges or writes. This includes a
mistaken retry carrying audio when nothing was held. Only a successful
nonempty retry_append at the accepted frame offset clears the hold.
A failed retry returns its own diagnostic and retains the original
cause. Charge retries as fresh attempts. After a split retry submit
the remainder explicitly. Use finish_prefix to salvage accepted frames.
Allow this explicit finish with or without a hold. Its report cannot
be confused with ordinary success. The writer cannot detect a call the
caller omitted. Compare the reported frames to the independently
planned count before installing a complete export.

A short, failed or uncertain transfer poisons the writer and forbids
both finishes. Keep temporary output private. Install only after the
intended finish succeeds and the sink closes successfully. A readable
file does not prove completion.

## Second cut · recovery after an application failure

Continue the 28 December consolidated recovery proposal, revision 2.
Add PCM32, omit private chunks and periodic header refreshes, and
remove finite-only admission and readback. Require a separate accepted
record for binding, wire layout and selectors before recovery code.

Use a separate binding for one take, fresh generation, exact zero-frame
template and its digest, source and record identities, slot placement,
nonzero maximum
append size and limits. Verify creation before accepting audio. Require
exclusive serialized access and a surviving coherent local system with
completed logical bytes still visible. Do not rely on a path or a
plausible header. Keep two separate 97-byte version-one progress slots
outside the WAVE file. Initialize both, then publish sequence zero in
slot zero. The record binds identity, generation, template digest, sequence,
frame count, exclusive audio end and maximum append size. CRC-32C checks
the body. A separate final marker controls visibility.

One completed nonempty append is one transaction. Retain the last visible
record. Clear the alternate marker if published and confirm completion.
Complete the payload and any length change, then complete the alternate
body, then publish its marker before acknowledging. Check exact replies
at every stage. Allow only one pending
append. No partial pending transaction may enter the proved prefix.
A published pending append can precede its acknowledgment. Distinguish
publication from acknowledgment in the report. Refuse a selected count
below a known acknowledgment as contradictory. Check sequence, adjacent count increase against the
append bound, identity, extent and integrity before trusting a record.
Under the stated conditions recover every acknowledged frame plus the
entire pending append if and only if published. Refusal never counts
as success. On sink failure stop admission, quiesce outstanding work
and use this same procedure and guarantee unless retained bytes were
damaged.

The caller supplies system continuity through installation. With all
other checks passing, established continuity permits certification.
If not established, return a reconstructed prefix with certification
false, flag the unverified tail and keep the originals. Contradicted
continuity requires refusal and retention. Never infer continuity from
the file itself.

Until finish the zero-length header can make the reader report a trailer.
A strict reader may reject it or show no audio. During final patches it
may see inconsistent sizes. Recover from verified records into separate
storage, reconstruct sizes from the immutable template, copy the proved
frames, pad, validate and install. Report unproved suffix bytes, whole
frames and remainder separately. Never certify extra audio by file length.
Preserve the originals, including any unproved suffix, until the caller
explicitly retires them.
During finish and recovery retain [H,E), template, binding and selected
record until verified installation. After an interrupted recovery
discard the incomplete copy and restart from the originals. Keep
recovery retryable on resource refusal.

**Guide wording.** Recovery covers an application failure while the
operating system and local storage keep running. After power loss, a
system crash or a break in that evidence, acknowledged audio may be
missing or damaged. Report what can be established and preserve the
remaining material for explicit salvage. Do not certify the take.

A future durable adapter would need ordered persistence of the binding,
audio before publication, record before acknowledgment and installation,
plus storage qualification including torn writes. Keep those barriers
outside the encoding and record formats. No such mode or fixed flush
cadence is selected here.

## Evidence, migration and reopening

Use the [reader sources](../../crates/audio/file/wav/docs/adr/0001-contract.md)
and [EBU Tech 3306 v1.1](https://tech.ebu.ch/docs/tech/tech3306v1_1.pdf)
for RF64. The July 2009 EBU specification has SHA-256
`b267870a54e82cbf45754ea171161465512888796c76b859e6cbf0bb3eff00af`.
Consult the specification privately. No source or document redistribution.
Use independent implementation and synthetic oracle authors. Record
inputs and review isolation before integrating either result.

Require independent header and plane expectations, strict reader replay,
odd padding, zero frames, exact and exceeded budgets, sparse size crossings
and malformed size controls. Use the previously pinned official FLAC tool
only as a black-box WAVE/RF64 input cross-check where supported. Record
the binary digest, commands and actual coverage. Report any unsupported
profiles separately. Require the independent oracle and reader for all.

From the first cut, drive a seeded model from exhaustive public error
classification and input shape tables. Compare every call, including
mistaken retries, partial attempts, refused samples, sink failure at
each request, accepted counts and exact final bytes. Check allocation-free
append and interrupt plain finish at every request. Inject faults.
For recovery test against false certification after system restart,
independently compare selectors, interrupt every transition,
exercise process termination, corrupted records and acknowledgment
boundaries, and compare all recovered frames. Require native qualification
and independent review for each implementation before adoption.
Reopen for a demonstrated wider layout, metadata requirement, changed
persistence contract or measured need for a different reservation.
