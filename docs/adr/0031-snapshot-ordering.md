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
to keep that arm as a cost reference even if faster.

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

For two words, three successful publications and one exhausted request,
with no handoff or one at either boundary, 832 prefixes including repeats
yield 1,792 accepted and 19,192 refused candidates. None accepts mixed
data. Dropping either payload edge, the presence edge, validation,
handoff or exhaustion each violates a check. This bounded enumeration
does not replace the production SC schedule and mutant checks.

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
per quarter) for 2.5 seconds and skips missed deadlines. A separate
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
