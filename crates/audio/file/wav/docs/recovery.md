# WAVE process-failure qualification

[Decision 0036](../../../../../docs/adr/0036-wave-binding.md) assumes a
surviving coherent local system. The store must retain completed writes,
provide independent evidence and maintain exclusive access. An interrupted
overwrite may leave each initialized byte old or new. CRC-32C checks a
record body only. No payload integrity or power-failure claim follows.

## Adapter procedure

### Before opening

1. Use private, distinct audio and progress objects on qualified local
   storage. Take exclusive ownership. Require completed logical writes
   and length changes to be visible to the next process. Buffered work
   that vanishes with the process does not count. Reject storage that
   cannot maintain these conditions.
2. Assign a nonzero 16-byte take identity and a fresh nonzero generation.
   Set the format, limits and maximum nonempty append in frames. Use a
   positive maximum no greater than the block limit or u32::MAX. Reserve
   two disjoint 97-byte regions outside the audio in increasing base
   order. Bases may differ by exactly 97. Both exclusive ends must fit
   u64. Bind the extent to the smallest applicable host, profile and
   sink ceiling.
3. Call `template` and retain exactly its first H bytes. Compute SHA-256
   over those bytes independently. Save the binding, header, digest,
   original object identities and evidence of system continuity outside
   the recording objects, where they survive process termination. Read
   them back and verify them before calling `Recording::create`. A path
   and a newly acquired lock cannot prove identity or continuity.
4. Register creation as positively unfinished. Keep this state distinct
   from complete and unknown. Missing or unreadable evidence means
   unknown. Never infer creation status from the two markers. Provide
   the transfer budget below. The recorder verifies the template and
   initial slots, then calls `confirm_creation`. Persist a discoverable
   completion record bound to this take and generation. Return success
   only on completion and read it back on the registry query. Admit no
   samples until creation succeeds.

### While recording

1. Split oversized input before submission. Keep one pending transaction.
   Record its start frame and length independently before sending it.
   Retain the unchanged audio until delivery. A clean refusal is not a
   published transaction. Correct the pending log when replacing it.
2. On nonempty success deliver the cumulative frame count, persist the
   delivery evidence, then call `acknowledge` with that count. Keep
   delivery and pending evidence coherent through interruption. Mark the
   count exact only if it covers every delivery and the possible pending
   transaction is accounted for. Otherwise use a proved lower bound or
   unknown. Publication can precede the reply.
3. If an earlier receipt is outstanding, deliver it first. A rejected
   audio submission still needs an explicit retry at the accepted offset.
   Ordinary append and finish keep reporting the first refusal. If a
   limit prevents retry, use recovery to extract the published prefix.
   After any transfer failure stop immediately. Never send an uncertain
   block again, even to a fresh take.
4. Deliver all receipts before finishing. Enforce the reported length
   and require successful close. Keep originals and any unproved suffix
   through verification. If truncating would discard evidence, prepare
   a separate copy instead.

### After interruption

1. Quiesce all access. Recover the original binding, verify identities,
   recompute the original header digest and use stable reads. Never use
   a mutable audio header as the template. Report established continuity
   only with evidence covering creation through installation. Use
   `Unknown` after a system restart. Use `Contradicted` for inconsistent
   identity or binding evidence. Never weaken history to make a check pass.
2. Supply the delivery and pending evidence and a separate private
   destination. A confirmed lower bound cannot prove that all audio was
   recovered. Supply at least two scratch bytes. When asked, independently
   inspect the complete destination for a clean structure, exact format
   and frame count. Do not infer those from successful writes.
3. `Unfinished` means no recording was acknowledged. `Incomplete` permits
   a fresh attempt from the originals with adequate resources. For
   remaining errors retain every input for investigation. A missing
   supporting record cannot establish an audio extent.
4. For a report, check `certified` first. If false, all audio is unverified.
   Show the salvage issue, excluded slot, selected slot, missing frames
   and acknowledged loss where present. Never install automatically.
   For a certified copy, `Whole` accounts for all admitted frames,
   `Missing` gives the exact unpublished loss and `Uncertain` gives
   its upper bound. Preserve all bytes past the selected end separately.
5. Install by take identity so repeating after an interruption cannot
   duplicate a recording. Verify the installed object and persist and
   check retirement independently before any explicit cleanup. On restart
   check retirement first so an already retired take is never called lost.

### What to tell the person recovering a take

Use frames per channel. Show every applicable discrepancy, including
when more than one applies. These independent examples use 950 copied
frames where a copy is available. Substitute the actual counts and
slot numbers from the report.

| Evidence | Example message |
| --- | --- |
| Certified, whole | All 950 admitted frames were recovered. |
| Certified, known pending loss | Recovered 950 frames. The last 50 frames were never committed and are missing. |
| Certified, pending unknown | Recovered 950 frames. Up to 256 more frames may be missing. |
| Continuity unknown | Reconstructed 950 frames. The system may have restarted. Check the entire copy before using it. |
| Exact receipt ahead | Lost 50 acknowledged frames from this copy. All 950 recovered frames are unverified. |
| Lower bound ahead | At least 50 acknowledged frames are missing from this unverified copy. |
| Damaged slot | Progress record 1 failed its check. Record 0 supports 950 frames. Treat the copy as unverified. |
| Pending log ahead | The next logged block starts 50 frames beyond the surviving record. The copy is unverified. That gap alone does not establish how many frames were acknowledged. |
| Short source | The record claims 1,000 frames. The file is 50 complete frames short. The 950 copied frames are unverified. |
| Unfinished | Recording setup did not complete. No frames were acknowledged. |
| Incomplete | Recovery did not finish. Keep the originals and retry with the required space. |
| No safe extent or failed checks | A supported copy could not be verified. Keep the originals for investigation. |

Report trailing bytes separately. They may include preallocation or a
partial frame. Do not describe them as a known number of lost samples.

## Capacity

Use the [plain writer budgets](../README.md) for audio. In addition to the
audio header, initialization writes two zero slots, a body and a marker
(four calls, 291 bytes). A nonempty append writes a body and marker
(97 bytes), plus a one-byte clear on reuse. Empty submissions never publish.
The fixed progress storage is two separate 97-byte regions. The worst-case
cumulative transfer reservation for N possible frames is 4 + 3N calls
and 291 + 98N bytes, calculated in u128. This allows one frame per append.
It is a work budget, not disk occupancy. Choose a real frame limit.
Budget readback, external evidence and installation separately.

Recovery reads at most 194 slot bytes. For a payload of B bytes and a
header of H bytes, the driver reads B bytes twice from the source and
writes and compares H + B + (B mod 2) bytes in the destination. Strict
inspection by the adapter adds work. Provide at least two scratch bytes.
Each payload pass advances by up to half the scratch length, capped at
65,536 bytes. A short positive read retries only the missing suffix.
An incomplete destination can be replaced and recovery restarted.
No reads of a preallocated audio suffix are needed.

## Author separation

Separate author sessions received frozen requirements for implementation
and independent tests. The protocol pair received the same specification.
For the store interface the implementation packet included the existing
plain writer module. Its test packet included public declarations only.
The coordinator checked logged commands and paths before integration.
The public test author also listed agent names and running status once.
That response contained no source, messages or test results. No other
project, network or reference code was read. Separation was by instruction
and audit. Packet SHA-256 values follow.

| Packet | SHA-256 |
| --- | --- |
| Record core and oracle | `ab3371a833fcbd03e7a868b69712a62f4658675b171725c7fd7e32c1094cafcf` |
| Store implementation | `c8d1af3c75730151859eb389b198ea654f56ebea3c81cceaa4a38c6469226f39` |
| Public tests | `7fd11e91a3550991ba9327fab273974d16f0dd6943d5400c4992d33798ffeaab` |
| Recovery amendment with existing writer sources | `80b1858b8fc6ddf02c8dfdf8da39f2322c658b375435490645274c0ce251b883` |
| Independent amendment tests with previous public tests | `a558f36b844620fbd53bc22d27482964adfaef3177555f1f40e02a857e027e54` |

The amendment used two fresh sessions under the same instructions and
audit. These two hashes identify the requirements in each packet.
The implementation role also received this package's affected modules,
and the test role received its previous public recovery tests.

## Reproduction and limits

~~~sh
cargo test --locked -p transit-audio-file-wav --lib recovery
cargo test --locked -p transit-audio-file-wav --test recovery
~~~

The [record oracle](../src/writer/recovery/records/pins.rs) checks wire
bytes, interrupted transfer prefixes, adjacent transaction constraints
and independent history. The [public tests](../tests/recovery.rs)
exercise transfers, creation and recovery against a scripted store.
Digest verification and inspection responses are simulated there.

On the first candidate the receipt regression accepted a third block
after refusing a second one, even though the second had never been
retried. The revised test fails on that candidate and passes after
the shared hold correction. The default virtual RF64 test reconstructs
4,294,967,297 mono PCM16 frames without allocating a large file. It
checks the header and transfer boundaries, including the scratch cap.
On Windows x64 with Rust 1.99.1 the public recovery suite rejected all
18 locally planted changes covering the transaction ceiling, creation
and transfer checks, pending history, binding, copy limits and RF64.
The plain writer produced identical bytes in 64 comparisons across
four encodings, one to eight channels and two mask forms.

A separate Windows x64 experiment used unbuffered application writes
through ordinary local file handles, with no persistence barrier.
Record three blocks of three mono PCM24 frames at 48 kHz, integer codes
1 through 9. Use slot bases 0 and 128 and a 16-byte recovery buffer.
Terminate a child process immediately after each successful write or
creation confirmation, before returning to the caller. The first five
cuts precede creation confirmation. For cuts 6 through 20 the expected
frame count increases by three at checkpoints 9, 13 and 17. Recover in
a new process. Check the exact payload, pad, strict inspection, lengths
and unchanged source objects. Repeat with a stale destination and kill
at each destination write and length change before retrying.

All 20 recording and 74 reconstruction interruptions met those checks
on Rust 1.99.1. The test controller supplied identity and continuity
facts. This qualifies neither a particular recording adapter nor host
restart, registry persistence, installation or retirement. Test those
separately before adoption.
