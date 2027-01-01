# 0031 · Snapshot store ordering study

Proposed only. If accepted after review, supersede only the snapshot
presence and payload store ordering in [0028](0028-bounded-publication.md)
and [the package contract](../../crates/realtime/publish/docs/adr/0001-contract.md).
Neither changes during this study. No production feature or new dependency.

## Decision to test

Compare the current all-SeqCst protocol, Release presence and payload
with both sequence markers SeqCst, and Release for all snapshot publication
stores. Keep every load, ownership transfer, and the entire terminal
protocol SeqCst. The middle arm is the candidate. No fences. No change
to sequence exhaustion, retries, delivery, encoding, lifetime or targets.
A 12-word publication currently uses 15 exchanges on x86-64. Reducing
that window can matter without implying proportional changes in contention.

## Argument requiring independent review

Preconditions for the candidate are explicit. One writer with a
synchronized handoff, no wrap and no stores on exhaustion. The odd
marker precedes presence and **every** payload store, each at least
Release. All precede the at-least-Release even store. The first
sequence load and every copied load must be at least Acquire. Both
Value and Empty require validation after all copied loads. Preserve
SeqCst on both sequence stores and both sequence loads for ordering
across slots. Keep claim and drop SeqCst too.

Use [Rust atomic orderings](https://doc.rust-lang.org/std/sync/atomic/enum.Ordering.html),
[release/acquire synchronization](https://eel.is/c++draft/atomics.order)
and [per-object coherence](https://eel.is/c++draft/intro.races).
Count versions by modification identity even for equal word values.
Initialization precedes use. One exclusive writer performs the odd,
presence, optional payload and even stores in that order. Role release
and successful reacquisition transfer the entire preceding prefix by
happens-before. Moving the guard between threads requires an ordered
handoff too. No publication reuses a sequence or modifies any word
on exhaustion.

An even entry load acquires its publication. All stores in that version
happen before the corresponding reader loads. Coherence excludes older
presence and, when present, older payload. At zero, only initial absence
or a later presence store is possible. For **each** later store read
(including a clear), its Release synchronizes with the reader's acquiring
load. That writer's odd store therefore happens before validation.
Sequence coherence excludes the earlier even sequence. Thus a validated
copy is whole, including Empty. A suspended writer cannot expose a
partial copy. Repeated sequence loads on one reader cannot go backwards.
Two read-only observers project to the same single-writer history. No
cross-reader simultaneous freshness follows.

Both SeqCst markers and both SeqCst sequence loads keep the original
total-order interval argument for Busy and Changed. A second writer
cannot interleave through the claim flag. Dropping Release on presence
or a payload word removes the edge excluding a future read. A fence
only at completion cannot fix it.

The all-Release arm retains the matching-pair argument but loses the
common SeqCst order of publication markers. With two preclaimed slots,
each thread publishes then reads the other. Both reading initial absence
is forbidden by the cycle in the shared SeqCst order of the middle arm.
Release stores alone no longer supply that exclusion. This is a reason
to reject that arm even if faster. The same problem occurs when a
publisher next loads an independent SeqCst flag while a reader sets
the flag before reading the slot. Both can miss the other operation.
Keep all-Release only as a measured control.

For the candidate, a successful read lies between an even store and
the next odd store in sequence order. For API-visible results, place
the internal stores just after odd and the internal loads just before
validation. Successful reads still copy that version. Failed attempts
discard the copy and report only sequence facts. Independent enumeration
found the same outcome sets as all-SeqCst for three bounded shapes:
three publications of two words with one handoff, two publications
with two successive reads, and two one-word slots. This is bounded
evidence. Relaxing validation alone or the odd store alone can survive
single-slot checks. Neither weakening is proposed.

## Gates

Run `python tools/verification/publication_memory.py`. The model
enumerates candidate reads from a fixed per-location writer order,
including prefixes stopped inside a publication. It retains coherence
and release/acquire edges and deliberately drops the additional SC
constraints for all three arms. Thus it overapproximates allowed
snapshot copies. It cannot establish progress, cross-slot ordering or
reachability of every negative example. Writer ordering is conditional
on the existing exclusive role proof. A missing handoff first permits
a stale writer load in the model. Reader projection and counter
translation rely on the same arguments as 0028.

The eight distinct complete three-publication histories of two words
give 32 accepted and 652 refused candidates. The original 832 prefixes
(including repeated histories, one refused fourth request and handoffs)
give 1,792 accepted and 19,192 refused. They add no distinct copy cases.
No accepted candidate mixes data. Dropping either payload edge, the
presence edge, validation, the assumed handoff edge or exhaustion violates
a check. The model assumes the handoff edge and fixed writer order.
It does not model the role flag or weaken claim and drop individually.
Independent bounded checks of the flag found sequence reuse possible
when either side loses synchronization. Do not credit the Python
enumeration with proving handoff or repeated reads.

The existing schedules assert SeqCst on every access, so they reject
this candidate. Retain them as a control. A future adoption requires
operation-specific ordering assertions on the candidate and a separate
schedule exploration of the actual protocol through its Word seam.
Require exhaustive weak-memory checks within declared bounds, including
real role transfer and cross-slot controls. Neither an SC-only schedule
nor a checker that weakens SeqCst loads can discharge the latter gate.

Run `python tools/verification/publication_order.py` with rustup
llvm-tools-preview. Generate three temporary libraries from the same
source by varying just the snapshot publication stores. Inspect the
12-word writer's machine code. The harness rotates order across three
trials. Idle times are means per batch of 512. Concurrent tails include
the clock reads and can quantize to zero. Sample the first 100,000
measurements at strides 64 reads and 128 saturated writes, and every
paced write. Count refusals over all attempts grouped into calls with
budgets 1, 2 and 16. Validate every successful payload and sequence.

The paced writer targets 120 updates per second (300 BPM at 24 clocks
per quarter) for 2.5 seconds and skips missed deadlines. Poll the
deadline on the writer thread for this test only. Host sleep skipped
145 to 185 deadlines per Apple trial in run 53080747796. Exclude
missed schedules from claims about sustained 300 BPM. A separate
0.75-second saturation run never sleeps. Both have a continuously
polling reader. Report actual publication counts. Neither models a
particular callback scheduler. Use dedicated hardware before claiming
deployment budgets.

Review the bounded reads-from model and negative controls independently.
Check emitted operations and native timings on both architectures with
identical workloads, including 12-word idle, paced and saturating cases.
Report reader and writer costs and refusal counts separately. A passing
bounded model does not prove unbounded correctness or hardware timing.
Retain 0028 if evidence fails or savings do not justify the weaker
contract. Reopen on a new observer, target, ownership model or changed
compiler lowering. Any adoption requires updated package instructions,
explicit cross-links in the superseded records and fresh qualification
of the changed library and consumer pin.
