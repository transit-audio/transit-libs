# 0016 · Prepared musical time

Extend [0002](0002-dependencies.md) with transit-time-musical. Keep
[physical timecode](0009-timecode.md) independent. A render split needs
the first eligible frame and a punch restore needs the first eligible
tick. The [review](../architecture/musical-time-review.md) shows why
using nearest for either search can move an event. The
[preparation study](../architecture/tempo-preparation.md) qualifies
one ratio, exact thresholds and immutable integer queries. Adopt the
[package contract](../../crates/time/musical/docs/adr/0001-contract.md).

Permit Rust's alloc library in this package for fallible off-thread table
and scratch reservation. No Cargo dependencies. A prepared table owns
its rows so a caller can publish a snapshot without a self-reference.
Borrowing callers do not allocate. Last drop belongs off the callback.
An allocator is needed at final link. Keep allocation instrumentation in
the external study. Other packages retain their allocation rules.

Avoid floating-point boundary tolerances, rounded segment starts and
unbounded exact work on the rendering thread. The cost is bounded table
size and potentially quadratic preparation. Reject unsupported inputs.
No clock, meter policy, scheduling, publication lifecycle or project
migration in this package. Use the existing project notices under
[0007](0007-source-credit.md). The study and implementation derive
independently from the equations, with original fixtures.

Require exact reference and allocation checks on native x86-64 and ARM64
before landing. Use [0013](0013-pinned-adoption.md) for any later adoption.
Keep DAW #862 and #863 open until both integrated paths and their controls
pass. Reopen for rate sources, precision, bounds, allocation or fractional
queries. No registry release.

Extended by [0017](0017-fractional-time.md) for fractional positions and off-thread retiming.

[Caller budgets](0018-resource-policy.md) supersede the count, work and scratch limits.
