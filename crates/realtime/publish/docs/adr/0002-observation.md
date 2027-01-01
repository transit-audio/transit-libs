# 0002 · Single attempts and controlled collisions

[0003](0003-fixture-hook.md) supersedes the layout and hook-state
restrictions only for snapshots compiled with `test-hooks`.

Extends [0001](0001-contract.md) and [0028](../../../../../docs/adr/0028-bounded-publication.md).
Keep every shared access sequentially consistent, the existing ownership
rules, storage layout, targets and the one-to-sixteen attempt budget.

A consumer with a bounded retry loop needs to distinguish an observed
writer from a finished replacement. A second probe would add a load
and could observe a different publication. Instead expose one attempt
as `observe()`. First odd or final odd gives Busy. A different final
even gives Changed. These are observations at the last sequence load.
Neither supplies data or predicts the next attempt. Matching even
sequences validate presence and payload exactly as before, including
absence. At most N+3 loads. Keep `read` and `Read` source compatible,
collapsing both failures to contention. Retry and pause policy belongs
to callers. The terminal protocol is unaffected.

Exercise the shared algorithm through per-call callbacks in a non-default
`test-hooks` feature. Stop immediately after odd and just before even,
or after first even and before validation. Skip reader callbacks on odd
entry. Do not add shared hook state or production waits. Hook calls can
block and are outside the realtime contract. A writer hook that unwinds
leaves the sequence odd. Refuse further writes in that test build and
discard the fixture. Keep hooks out of production graphs, including
feature unification through normal and build dependencies. Separate
shipping and test invocations. No new dependencies.

Require forced schedules, existing schedule and mutation checks, negative
feature checks, native success-path inspection with and without arc, and
sixteen-collision timings with and without caller pauses. See
[qualification](../qualification.md). Reopen if the success path
adds work, a new collision cannot be forced or a hook reaches production.
