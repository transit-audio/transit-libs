# 0017 · Fractional musical time

Extend [0016](0016-musical-time.md) with the [fractional contract](../../crates/time/musical/docs/adr/0002-fractional.md).
The [study](../architecture/fractional-time.md) found that independent
revisions suffice for live fractional continuation. Exact retiming across
edits needs a joint threshold. Published transition tables would couple
a caller to an adoption order and require storage for each possible pair.

Use one higher precision preparation and one kernel, with explicit
off-thread replay for uncertain integer placements. Keep the original
entry points, errors and count contract. Extended preparation and exact
placement permit temporary fallible storage and cancellation. No new
dependencies, runtime dispatch, clock ownership or publication rules.
Integer adoption can continue at the prior pin. Adopt new capabilities
separately after verifying native arithmetic, read allocations, resource
failure and the downstream consumers. Reopen for changes to precision,
limits, scratch, cancellation or supported source representations.

[Caller budgets](0018-resource-policy.md) supersede the count, work and scratch limits.
