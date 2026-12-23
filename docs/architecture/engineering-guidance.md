# Engineering guidance

Transit Libraries is a collection of independently usable Rust capabilities,
not a second DAW or a place to accumulate shared code. The goal is to contain
complexity behind stable, enforceable contracts so applications can compose
qualified components rather than continually reimplement their foundations.

This guide explains how to apply our existing requirements. The
[repository instructions](../../AGENTS.md), [contribution guide](../../CONTRIBUTING.md),
[accepted decisions](../adr/README.md) and domain/package contracts govern.
This document does not amend an ADR, authorize a new package, change a release
gate or authorize publication. Resolve conflicts at the owning decision.

## 1. Build capabilities, not catalogs

A feature list describes what a product should do, not how its foundations
should be designed. A function, command or module existing does not establish
that a capability works. Establish the behavior through a small working
vertical slice, then generalize only where the evidence supports reuse.

Prefer a module until a real independent consumer needs a coherent capability
with its own API, tests and compatibility lifecycle. An extraction must answer:

- What independently useful problem does it solve, and who consumes it?
- What state, invariants and decisions does it own?
- What inputs, outputs, errors, edge cases and resource limits does it promise?
- What decisions remain with the caller, and why?
- Can the package be built, tested and used without application context?

Do not create speculative abstractions, placeholder command catalogs, umbrella
APIs or complete processors merely to make the package inventory look complete.
A proven one-consumer implementation can remain where it is. See
[domains and packages](../adr/0001-domains.md) and the [extraction review](extraction-review.md).

## 2. Make boundaries real

A package boundary should be an engineering boundary, not just a directory
boundary. Callers should need to understand the public contract, not the
implementation internals. The component that owns an invariant must enforce it;
do not depend on unrelated components remembering to call operations in a
particular order.

Separate mechanism from policy when they have distinct ownership. For example,
a biquad processes samples with normalized coefficients; coefficient design
belongs elsewhere. A smoother can evolve state using a caller-supplied decay
without deciding how a particular processor translates milliseconds into that
coefficient. Do not force unlike behaviors through a common API.

Direct dependencies toward primitives. Keep unrelated capabilities independent.
No production dependency on a DAW, UI, engine, project model, desktop service
or sibling application checkout. Review necessity, features, licensing and
numerical consequences of every dependency, including optional, build and
transitive dependencies. Keep reference implementations and measurement tools
development-only. See [dependency direction](../adr/0002-dependencies.md).

## 3. Define behavior as a contract

For each capability, document the public API and the domain it accepts.
Depending on the problem, include:

- Units, representation, precision and valid input range.
- State ownership, initialization, reset and transitions.
- Error behavior, boundary conditions and special values.
- Ordering, storage ownership, concurrency and resource bounds.
- Numerical accuracy, reproducibility and compatibility guarantees.

Express the guarantees as types and constrained operations where this makes
them harder to violate. Avoid extra machinery that does not enforce a useful
invariant. For real-time consumers, specify which operations allocate, block
or require setup outside the callback; do not claim real-time suitability
without evidence.

Use the [numerical contract](numerics.md) for all applicable arithmetic, and
document package-specific guarantees in the owning ADR and API documentation.
Preserve the declared contract through optimization and migration. Do not
assume a difference in precision or arithmetic formulation is a defect.
Investigate changed guaranteed bits before revising fixtures; a different
implementation is acceptable only within the documented contract.

## 4. Qualify the component independently

A passing test suite is meaningful only to the extent that its tests establish
the claimed behavior. Begin with the contract and test its observable effects.

- For a regression, demonstrate failure against the original behavior and
  success after the fix. Verify that a negative control detects the defect.
- Use independent reference calculations, fixtures and invariants; avoid a
  reference that merely repeats the implementation's assumptions.
- Exercise error paths, boundaries and state transitions. Record the input
  domain and limitations of any observed parity or accuracy result.
- Preserve reproducibility across qualified targets, compiler versions,
  profiles and features. Compilation is not execution qualification.
- Verify packages and minimal consumers outside the workspace, not only
  through a convenient development configuration.
- Report actual results, including failed, skipped and unexecuted checks.
  Do not weaken tolerances or revise expected values simply to turn a gate green.

Independent review should attack the behavior and evidence, not merely confirm
that the code resembles the design. Fix the underlying failure class rather
than accumulating exception paths. If repeated reviews expose the same class,
reconsider the model, contract and test instrument before extending the design.

See [automated and consumer verification](../adr/0004-verification.md),
[numerical compatibility](numerics.md) and [contributing](../../CONTRIBUTING.md)
for the required checks. Reviews and release qualification remain distinct.

## 5. Measure before optimizing

Correctness, numerical fidelity and real-time constraints are requirements,
not optimization targets that can silently be traded away.

Establish a reproducible baseline, measure representative inputs and compare
the candidate under the same conditions. Distinguish microbenchmarks from
end-to-end integration costs. Report benchmark context and observed regressions
honestly. Do not replace an existing application path solely because an extracted
implementation passes isolated tests.

Optimize at the level of the algorithm. An accelerated implementation may
win only for particular channel counts, input distributions or architectures.
Compare scalar and accelerated paths, including state and exceptional inputs,
and qualify dispatch on the hardware for which it is claimed. Keep a simpler
path if the evidence favors it.

Before attributing a timing difference to a change, show that the comparison
can tell two copies of the same source apart from two different sources.

- Give every variant the same memory. Reuse one input, output and scratch
  allocation across variants, or allocate identically and report it. Separate
  allocations alone have produced a 1.25 ratio between identical loops.
- Include an identical-source control. Build the baseline twice under
  different names and report the ratio between the copies. That ratio is the
  resolution of the measurement; a smaller difference is not a finding.
- Measure a contested result both ways: all variants linked into one
  executable in rotated order, and each variant alone in its own executable
  as a consumer would link it. Treat a difference that appears under only
  one arrangement as unconfirmed.
- Expect layout sensitivity. Loops costing less than a nanosecond per sample
  have moved by 15 to 25 percent between compilers and between executables
  with unchanged source. State acceptance for such loops as an absolute bound
  per case, not as a ratio to one from a single build.
- Report the compiler, target, pinning, host load, repetition count and the
  statistic used. Under load prefer minima over repeated alternating runs.
  Do not change an implementation to chase a difference that the controls
  do not confirm.

The [AIFF reader comparison](https://github.com/transit-audio/transit-libs/issues/24)
records the measurements behind these rules.

Tune the smallest responsible component. If an application exposes a resampling
problem, the preferred investigation reproduces it in the resampling package
without building the application; the application then qualifies adoption of
the fix in context. Do not promise faster builds simply because code has moved:
measure dependency invalidation, compilation, linking and test feedback.

## 6. Preserve provenance and compatibility

Keep a verifiable source record. Review inherited material and third-party code,
tests, fixtures and generators before extraction or distribution. Independent
implementation requires independently authored code and tests against documented
behavior, with provenance-reviewed reference fixtures where appropriate. It does
not remove the obligation to review provenance and applicable notices. Keep the source evidence and required licenses as directed by the
[extraction decision](../adr/0005-extraction.md) and
[source-credit decision](../adr/0007-source-credit.md).

Version packages independently. A consumer should be able to update one
capability without an unrelated package release. Treat promised behavior,
including documented numerical bits and error bounds, as part of compatibility;
record incompatible changes and migration instructions in the owning decision
and release notes. See [compatibility and releases](../adr/0003-releases.md).

## 7. Qualify composition, not just constituents

Independently qualified primitives reduce the problem an application must solve.
They do not prove the application correct. Check integration against the actual
consumer: its state transitions, configuration, scheduling, resource limits and
interactions with other components. Migrate one consumer at a time, retaining
the old path until adoption evidence supports replacement. Only released
dependencies, or commits pinned under the
[adoption decision](../adr/0013-pinned-adoption.md), may replace the original
application implementation, as specified in the extraction decision.

A package is ready for consideration only when its purpose, ownership,
dependencies, contract, implementation, tests, numerical and performance
evidence, packaging and provenance are understood, with remaining gaps explicit.
Package readiness, downstream adoption and publication are separate decisions;
follow the [release checklist](../release-readiness.md).

## Working principles

- Simplify the design, never the engineering effort.
- Evidence before speculation; distinguish observations, inference and decisions.
- Fix the class, not the counterexample.
- Preserve correctness without pursuing unnecessary perfection.
- Build vertical slices and use independent review proportionately.
- Contain complexity rather than redistributing it.

Success means developers can consume a capability without knowing its
implementation, maintain it without rebuilding unrelated systems, and establish
that it still honors its contract after a change.
