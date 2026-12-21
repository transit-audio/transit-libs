# 0004 · Explicit off-thread operations

Supersedes the interface of [0003](0003-resources.md) under
[0019](../../../../../docs/adr/0019-explicit-policy.md). Keep the arithmetic,
domain and visit definitions. A difficult exact placement can require
millions of limb visits. A mutable options object with unlimited defaults
made accidental admission easy and erased previous charges on reuse.

Replace prepare_extended and the mutable budget variants with prepare
on each table and place_in on the source. Pass Limits by value and Stop
separately. Consume Report.result and Report.usage on either outcome.
Map estimation also scans input, so give that scan separate limits and
polls. Count-only estimates stay constant time. No implicit preflight.
Allow zero charge. Never count a denied reservation or refused scan.
On failure keep earlier charges and peak but retain no new payload.
Cancellation is cooperative. Measure entry, poll intervals and exit
without promising a deadline. Keep reads and their proofs unchanged.

Try the caller-owned sequence meter in an executable example. Deduct
spent visits even on failure. A successful table remains live until the
caller drops it. Peak includes concurrent scratch, which is released
on return. Never sum independent peaks. Validate overlapping lifetimes,
retry, cancellation and one-short allowances with exact controls.
Reopen for new consumers, work definitions or latency requirements.
