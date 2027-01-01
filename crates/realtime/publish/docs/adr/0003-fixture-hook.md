# 0003 · Stop plain observations in test fixtures

An adapter can incorrectly turn a completed replacement into a busy
writer. Substituting `observe_with` bypasses the very call under test.
A writer alone cannot force a complete publication between the two
sequence loads of a specific read. Reopen [0002](0002-observation.md)
for this missing schedule.

Supersede its storage restrictions only under `test-hooks`. Give each
snapshot an optional function pointer set with exclusive access before
sharing. No process registry, captured state, allocation or additional
synchronization. The const constructor leaves the pointer absent.
Only `observe` passes it to the existing attempt. The function chooses
which named point to act on. It may block or panic, so this is test
instrumentation. A reader unwind abandons the copy without writing the
slot. The harness owns cleanup. Do not recursively observe the fixture.

Keep the explicit hook methods independent. No migration for existing
callers. Continue separating tests from shipping artifacts. Reject
changes in shipping size, alignment or probe instructions against
2063838e on either shipping profile. Require position, isolation,
unwind and collision [checks](../qualification.md), including the
consumer's own failure-class mutation before claiming adapter coverage.
Reopen if fixture setup needs late mutation or additional state.
