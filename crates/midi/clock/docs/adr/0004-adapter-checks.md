# 0004 · Adapter conformance tests

An estimator receives translated timestamps, loss markers and generations.
It cannot tell whether an adapter chose the wrong time origin or silently
reused an old generation. A correct final BPM can hide those mistakes.
Exercise the consumer's own adapter against a fixed catalog under the
non-default `test-support` feature. A separate package would require
coordinating versions for a protocol tied to the exact source contract.
Keep the normal build unchanged. Enable this feature on a development
dependency and check the default build separately because Cargo can unify
features in a test build.

## Test boundary

Start each trace from an isolated adapter. Drive synthetic operations in
order with explicit nanoseconds, source ownership and clock origins. No
wall clock, I/O, threads, allocation, dependencies or production hooks in
the checker. A recording shim must observe actual submissions, queries
and diagnostics. Never manufacture observations from expected answers.
The adapter can live in another repository and need not use any example
driver supplied here.

Report each rule separately. A missing required observation or unavailable
operation makes that rule incomplete and cannot pass. Report the shortest
failing action prefix among the fixed traces for a rule, breaking ties in
catalog order. Retain the expected and observed evidence and the applied
watermark policy. This is a shortest catalog witness, not a global proof.

## Obligations

1. Map a known device origin before ingestion. Preserve a delayed stamp
   distinct from receipt. Include a causal boundary one nanosecond apart.
2. Issue fresh generations under one owner, including across two reopens.
   Reject a stale queued event and a competing owner's attempt.
3. Anchor untimed ordered loss at the preceding producer receipt. Discovery
   and the next message have different times.
4. Refuse an unmapped origin even when numeric timestamps coincide.
5. Query at receipt time. Include a delayed Clock spanning expiry.
6. Drain first. Use a stall for silence only while counting. Before Start
   and after Stop retain the last accepted Clock receipt independently.
   Distinguish a newly rejected stamp from a persistent flag.
7. Submit watermarks on every control of a source or none. Reject
   inconsistent controls or normalize without inventing counts. Observe
   the policy and the actual submissions in both input orders.
8. Inject residual leading stamps at the mapped input boundary. Confirm
   loss and unavailable current timing after expiry despite continuing
   receipts. Keep cadence loss distinct from transport silence.

Pin conforming and faulty observations for every rule. Reopen the catalog
when a real adapter demonstrates a missing obligation. Passing cannot
establish hardware calibration, the accuracy of the recording shim,
global uniqueness, race freedom, unseen input loss, thread ownership or
real-time suitability. Check allocation, locking and execution bounds in
the actual application separately.
