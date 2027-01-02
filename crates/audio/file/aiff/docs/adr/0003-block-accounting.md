# 0003 · Charge the full admitted writer block

Amends the validation and retry rule in [0001](0001-contract.md).
Reader accounting is unchanged.

The writer already checks that the complete block and final patches
fit before packing. Charging at every sample repeats checked operations.
Stopping on the first bad sample permits cheaper retries but puts a
branch inside the packing loop. Packing speculatively and rescanning
would examine some samples twice. Charging through an internal group
would expose group size in the public budget.

After admission, charge one append step and the entire encoded payload
once to work, and that payload once to inspected. Scan all samples once.
Keep the first failure in frame then channel order. Store only the first
error and its index, independent of the block length. Never reread the
input to locate an error. Scratch may change. On sample rejection, do not write, advance
the frame count or consume the pending pad. A sink error remains terminal.

## Retry and migration

A rejected first sample in 4,096 stereo 24-bit frames formerly charged
three payload bytes. It now charges 24,576, just like a bad last sample.
Budget a complete attempt for each retry. Check fit again before retrying.
A refusal during admission does not scan the payload. The previous prefix
can still be finalized, subject to sink success. Admission already reserves
the larger pad obligation of the old and proposed prefixes plus patches.
The empty writer and odd-length prefixes follow the same rule.

Partitioning changes the cost of rejection. The same invalid sample in
a 64-frame stereo 24-bit block costs 384 payload bytes instead of 24,576.
Each nonempty attempt also costs one work step. If earlier blocks succeeded,
their frames remain committed. Splitting a block changes that commit point.

Admission needs more headroom than a rejection consumes. Allow the payload
and step plus 13 work units for finalization and one more if either the
current or proposed payload is odd. Rejection spends only the payload
and step. Finalization uses the actual prefix parity. For example, an even
prefix and a rejected odd append need one more unit at admission than the
eventual total with finish. Replaying with only the observed total can
therefore refuse the append before validation.

## Evidence and review

The original implementation and test sessions independently applied the
amended behavior to their prior work. We reconciled their new commands
and output bytes against the original audit. The implementation author
read the prior writer. The test author read the approved interface.
Neither received optimization prototypes, new fixtures from the other
author or external implementations. The earlier performance experiment
does not qualify this implementation.

An early rejection can cost a full scan. Compare first,
middle and last failures, mixed sample errors, repeated retries, exact
and one-short budgets, odd pads, sink failures and successful bytes.
Reopen if native results do not justify the cost, the reserved finish
fails or an established caller requires a different retry contract.

[0006](0006-recovery.md) supersedes implicit retry and ordinary prefix completion.
