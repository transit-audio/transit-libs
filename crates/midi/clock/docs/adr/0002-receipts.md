# 0002 · Untimed loss and period selection

[0003](0003-causal.md) narrows period selection for early queries.

The producer can report a missing message at an ordered cut after a
consumer poll. Giving it the next receipt can invent a stall. Backdating
it past an emitted stall would contradict delivered facts. This amends
[0029](../../../../../docs/adr/0029-clock-messages.md) and
[0001](0001-contract.md) only for explicitly untimed loss.

Keep two monotonic frontiers per generation. Timed messages and polls
must respect the receipt frontier as before. Every accepted input emits
a change at its effective receipt. A poll emits a fact only for a stall,
at the first expired nanosecond, even when discovered later. These facts
advance the fact frontier. Both frontiers start at zero on reopen.

For an untimed loss the caller supplies the previous producer receipt
(zero before the first). Use the later of this anchor and the fact
frontier. Deliver any due expiry through that instant before the loss.
Return the effective instant with the change. Advance the receipt frontier
only if the instant exceeds it. Reject generation or ordinal errors before
any expiry. No other input may bypass receipt order. Equal anchors are
ordered by input ordinal. Drain timed messages before polling through
their receipts. Nothing here permits late delivery of a timed message.

A single receipt frontier cannot distinguish a poll with no output from
a delivered stall. One additional u64 in Source and a constant number
of comparisons suffice. No replay, allocation or change to transferred
words. Known omissions still use serials and control watermarks.
Attachment, outbound numbering and provisional periods belong to callers.

Snapshot selection uses the existing current-period test, otherwise the
last admission with its timestamp, otherwise no answer. Historical values
are for holding only. The timeout, phase and advance rules are unchanged.

Keep timed loss for known receipts. Pin the 13-second batching witness,
poll and tie cases, exhaustion, and exact timeout boundaries. Reopen if
producers need to revise already delivered facts or serialize the source
for resumption.
