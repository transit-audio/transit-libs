# 0036 · WAVE process-failure recovery records

Accepted contract for the second cut. See the
[qualification record](../../crates/audio/file/wav/docs/recovery.md).
[0035](0035-wave-output.md) defines the plain writer, header profiles,
transfer rules and whole-submission commitment. This decision completes
its recovery protocol. A patched length alone cannot distinguish
acknowledged audio from preallocation or interrupted output. A single
overwritten checkpoint can destroy the only known prefix. Retaining
two slots preserves the last publication while reusing the other.

## Ownership and preconditions

Select process-failure recording explicitly at construction. Restrict it to
unknown-length reserved profiles in ADR 0035. No private metadata, periodic
patches, previews, compact headers or inference of layout. Preserve all
binary32 bits. A single application adapter owns the two bound objects
(audio and recovery store), a separate trusted binding, quiescence,
exclusivity, generation assignment, continuity evidence, queued audio,
acknowledgments and installation. The library never opens a path, infers
identity, certifies a filesystem, or performs disk I/O. It validates
supplied records and transfer outcomes, proposes actions and checks
responses. Construction and append use caller storage only.

The independent binding contains the process-failure mode, creation limits,
a nonzero 16-byte take ID, fresh nonzero u64 generation G, verified object
identities, ordered disjoint slot bases, an immutable zero-frame template
[0,H), its SHA-256, format, stride S, permitted sizes and maximum
transaction F in 1..u32::MAX. Caller independently computes and verifies
SHA-256 over exactly H bytes, preserves the template and supplies the
verified digest. Never use a digest in place of the template. Independently
rebuild and compare the template. H is 80, 104 or 116. A new epoch requires
new initialization. No generation scan or reuse.

Require uninterrupted coherent local storage, visible completed logical
writes and EOF changes, no damage to retained bytes, readable source,
sufficient resources and a separate recovery destination. No deferred user
buffer counts as completion. Complete every dependent transfer in order.
During interruption an overwritten initialized byte is old or new, including
the one-byte marker. An uncommitted payload suffix may be arbitrary. No
sector atomicity or per-append sync assumed. No crash-of-system guarantee.
Future persistence barriers and storage qualification belong to a distinct
adapter mode. Slot offsets are supplied independently so physical isolation
may change without changing the record.

## Wire and creation

Each fixed slot is 97 bytes. Integers are unsigned little endian. Offsets
give fields in storage order.

| Offset | Width | Field |
| --- | --- | --- |
| 0 | 4 | ASCII WRCP |
| 4 | 2 | Version 1 |
| 6 | 2 | Length 97 |
| 8 | 16 | Take ID in byte order |
| 24 | 8 | Generation |
| 32 | 32 | Template digest in standard byte order |
| 64 | 8 | Sequence n |
| 72 | 8 | Complete frames f |
| 80 | 8 | Exclusive unpadded audio end E |
| 88 | 4 | F |
| 92 | 4 | CRC-32C of [0,92) |
| 96 | 1 | 00 unpublished, A5 published |

CRC-32C uses reflected input and output, polynomial 0x1EDC6F41, initial and
final XOR 0xFFFFFFFF. ASCII 123456789 yields 0xE3069283. It protects the
record body against accidental damage only. It provides no payload,
persistence or acknowledgment evidence.

Check storage capabilities and qualification before creation. Capture
continuity evidence at creation. Store binding, complete template and
evidence independently where they survive process termination. Read back and
verify against the originals before sequence zero. Verify the initial audio
template and two initialized zero slots. Publish n=f=0 and E=H in slot 0 by
completing the body then the marker. Verify creation and persist and check a
discoverable creation-complete record bound to take and generation before
admitting or acknowledging audio. Distinguish provably unfinished creation
from missing or unreadable evidence. Two zero markers do not establish
unfinished creation. Preserve ambiguous objects for investigation. No
guarantee before creation completes. Keep selected slot and state in memory
during uninterrupted recording.

## Transactions and completion

Report overhead per track before admission. Reusing a published slot adds
three writes of 1 + 96 + 1 = 98 bytes per nonempty append. A known clear
marker costs two writes and 97 bytes. Reserve the worst case.

Validate one whole submission, reserving close work and all slot transfers
before admission. The caller splits oversized blocks explicitly outside the
callback. Empty calls never publish. A proposal must bind to exactly p
frames with 1 ≤ p ≤ F and exactly p × S bytes, same immutable binding, next
sequence n+1, count f+p, new end E+p × S and permitted padded size. Use
checked widened arithmetic for every count, offset and product. No wrap.
Reject inconsistency before mutation. Keep the identity, length and bytes of
the sole pending append unchanged. Clean refusals follow ADR 0035, including
explicit retry in frames.

Retain the selected record. Clear an A5 alternate marker to 00 and confirm
completion before writing the payload. Skip a known zero. Write exactly the
submitted bytes at E and confirm the full transfer and extent. Write exactly
the alternate body [0,96), confirm, then write A5 last. Visibility
publishes. Only acknowledge after successful marker completion. No further
transaction until acknowledgment delivery. Never resubmit an uncertain
write. Any short, failed or abandoned mutation stops admission permanently.
Quiesce and recover from retained evidence including after a poisoned sink.
A failed marker write may already have published the append. The caller must
take this recording through recovery. The library never replays the block
into this or another take. Blind replay can duplicate audio.

Require no pending append at finish. Use only ADR 0035 patches. Keep audio
[H,E), binding, template and selected record available through verified
installation. Never truncate below padded W. Preserve originals and any
unproved suffix until the caller explicitly retires them. Use a separate
output if cleanup would destroy evidence.

## Selection in canonical first-error order

1. Check ownership, quiescence, qualified storage, continuity status (stop
   only for contradiction, continue when not established), identities and
   binding integrity. Then check ID, G, F, template length, verified profile
   and digest, stride and fact position, ordered nonoverlapping slot bases
   and representable ends, then the minimum of host, profile and sink limits
   bound at creation. Establish audio length L and recovery length
   independently, and require both fixed regions present before reading
   either.
2. Process slot 0 then 1. Require marker. Ignore the body for 00. Refuse any
   other marker except A5. Require all 96 body bytes for A5. Retry short
   reads only to complete the missing range under the same stable view.
   Missing optional bytes alone cannot affect selection.
3. Validate each published envelope in this order before filtering
   generation. Exact size, magic, version, length, CRC, matching nonzero ID,
   generation in 1..G and positive F. Ignore a valid older generation
   without interpreting its historical layout or counts, even after finding
   a current slot.
4. For each current slot check digest and bound F. Require n=0 iff f=0, n ≤
   f ≤ n × F using u128, E=H+f × S ≤ L and representable padded output W
   within the creation ceiling. Extra suffix may exceed the output ceiling.
   Never discard a bad current slot to fall back to the other.
5. Refuse no current match. A single match suffices. Equal sequences require
   identical records and retain slot 0. Otherwise require successive
   sequences and frame increase in 1..F. Choose the larger sequence
   regardless of slot. Refuse contradiction with independently proved
   acknowledgment or pending history, including selection below a known
   acknowledgment.
6. Report first failure by stage, clause, field, slot, absolute byte and
   observed/required values where available. Use first absent byte for
   missing storage, base+96 for marker, base+received prefix for incomplete
   body, field start otherwise. Zero pairing precedes count feasibility at
   +72. Pair faults name greater sequence, slot 1 on a tie, +64 for a gap
   and +72 for conflicting duplicates or invalid increase. No slot for
   absence of any current record.

## Acknowledgment evidence for step 5

Report the evidence class and value separately from pending history. R
denotes selected complete frames.

- Exact last delivered count A requires R = A or R = A + p for an
  independently established pending append p. Check position and length
  against history. Exact loss p requires exact A, proved pending p and R =
  A.
- A proved lower bound Amin conflicts only with R < Amin. It cannot
  establish whole recovery or exact loss. With Amin = 48,000, R = 62,400 is
  admissible and even R = 48,000 does not prove no append is missing.
- Absent evidence adds no test. Never derive A from a slot.

Whole recovery requires exact proof no admitted frame is missing. Otherwise
preserve uncertainty unless exact loss is established.

## Reconstruction and outcomes

Under the stated assumptions recover every acknowledged frame and the entire
pending append iff published. Refusal never counts as success. Rebuild the
prefix exclusively from binding and selected count R. Report required padded
size W before copying. An undersized destination gives Incomplete and
permits another destination. Copy exactly [H,E) without conversion to a
separate destination and add a zero pad for odd length. Independently verify
file length W, header, pad, strict inspection, frame count and payload
identity. Compare all binary32 words literally. Never reuse mutable header
values or resume appending to the original. Restart interrupted
reconstruction from unchanged originals.

The caller supplies continuity as established, not established or
contradicted through installation. Only established continuity with all
checks passing permits certification. With missing evidence and all other
checks passing return Reconstructed, certified=false, no automatic
replacement. A known system restart alone means continuity not established.
Reconstruct what the records support and report all audio unverified.
Contradiction means mismatched objects, identity, take, generation or
template and refuses certification. Preserve originals for explicit salvage.
Paths, clocks and reacquired locks cannot prove continuity.

Report R, E, L, unproved suffix L−E in bytes, whole frames and remainder,
sequence and slot, continuity, certification, verified length, independent
acknowledgment and pending evidence and bounds as available. Never infer
pending history from suffix bytes or record markers. Certified outcomes
distinguish whole recovery, one known missing unpublished append p with
exact loss [p,p], and unknown pending status with [0,F] or a tighter proved
interval. Report other application exposure separately. Incomplete covers
retryable interruption before a required read begins or during separate
output construction or verification. A failed mandatory stable read, known
invariant failure or contradictory history refuses this attempt. Preserve
originals and revalidate all evidence on retry.

The unproved suffix can include large preallocated zero regions. Install
verified copies idempotently by take identity, without replacing or removing
originals. Record and verify retirement independently before explicit
cleanup. Interrupted installation or retirement must neither duplicate a
take nor report a retired take lost.

## Unverified prefix after failed certification

The selection rules above remain the only path to certification. A strict
refusal alone used to leave callers without a readable copy even when
part of the take survived. Retrying with less evidence hides damage.
Instead, on the three discrepancies below, automatically attempt a
separate reconstruction from the same stable observations. No second
call or change of evidence is necessary. Never turn a failed selection
into a certified fallback. The version, checksum, bytes and write
protocol are unchanged.

1. If a delivered count exceeds the supported frame count, report
   **loss of acknowledged audio**. Report the difference in frames as
   exact for an exact receipt or as a minimum for a lower bound. This
   exceeds the normal pending-block guarantee. Retain the original
   evidence and do not use it to extend the output.
2. A damaged published body (magic, version, length or CRC) cannot
   establish a count. Report its slot and fault and use the other
   independently valid current record. Never infer the damaged
   sequence or certify the surviving slot. A short mandatory read is
   still a read failure. A valid but foreign identity is a contradiction.
3. Validate recorded ends independently of source length. If audio
   falls short, take the greatest complete frame prefix bounded by
   both the selected record and available bytes. Report the claimed
   count and missing frames including a partial final frame. Preserve
   the remaining bytes, including fragments, in the original.

If an otherwise possible pending append starts beyond the supporting
record, report the excess in frames and return the same unverified
prefix even after rollback or with unknown or stale lower-bound receipts,
without inferring additional acknowledged loss from the pending log.

Combine these facts when applicable. Keep the original strict issue,
the supporting slot, the reconstructed count, continuity and each
discrepancy separate. No normal pending-loss bound applies to this
unverified copy. Apply all ordinary destination, reconstruction and
inspection checks. Never install it automatically. Preserve all inputs.
This applies even if continuity was asserted. Broken evidence defeats
the guarantee regardless of the host report.

Without a valid current publication there is no supported extent.
Without the complete header region even a zero-frame source has no
proved starting boundary. Preserve the specific refusal in either case.
An intact header region and a proved zero-length prefix permit an empty
copy with the same warnings. Unrelated failures such as conflicting
valid records, impossible pending evidence, or untrusted bindings remain
refusals. Reopen this rule before extending salvage to other failures.

## Reopening and qualification

Reopen before changing the failure model, storage assumptions or wire
profile. A durable mode requires a different selector even with unchanged
bytes. A torn sector could leave A5 over damaged bytes with a good
alternate. Never reinterpret process-mode evidence as durable.

Exercise interruption at binding, creation completion, installation and
retirement. Cross acknowledgment classes with pending evidence. Check
restart and destination retry.

Use independent selectors and source-independent vectors. Interrupt every
stage including repeated recovery, verify adjacent count upper bound, stale
envelopes, bad newest record, missing storage and both continuity failures.
Exercise the published-before-reply window and sink poison at each transfer.
Reproduce process kills under qualified storage. Compare exact audio,
headers, suffix evidence and certification. Reject mutants including blindly
newest and stale fallback. No power-loss testing or durability claim.
