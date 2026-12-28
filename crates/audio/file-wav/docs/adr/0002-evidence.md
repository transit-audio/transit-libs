# 0002 Allow diagnostic and evidence growth before adoption

Accepted for G1 before its first consumer pin. Supplements
[the inspection contract](0001-contract.md).

## Context

Independent consumer review found that an exhaustive match on reasons,
a report literal or a fixed-size budget array couples callers to the
complete list of findings, fields and resource counters. The first
reader has 63 reasons and 15 dimensions. A new diagnostic should not
require every caller to rebuild its policy around a new list.

## Decision

Mark diagnostic and dimension enums and returned evidence records
non-exhaustive. Preserve construction of caller inputs, including
revision, span, window and request literals. Keep empty storage
initializers available. Make the backing arrays and dimension count
private. Use named dimensions with `Limits::UNLIMITED.with(...)`,
`Usage::ZERO` and the existing getters.

Extend the same rule to the evidence enums Scope, SizeSource, Family
and Representation. Treat an unfamiliar format as unsupported. Keep
the submission and delivery protocols closed so callers must handle
a change to the state machine explicitly.

Dimension discriminants and their numeric casts are implementation
details. Consumers name each policy limit. There is no demonstrated
need for a public counter iterator yet. Keep the required constructor
arguments explicit so any additional mandatory input needs a caller
review.

The reader still decides eligibility. A caller encountering an unknown
failure must retain the refusal. An unknown diagnostic cannot establish
that a range is safe to read. This decision preserves proof order,
charges, limits and sample access semantics.

## Alternatives and consequences

Freezing every list would make additions source breaking. An opaque
report plus getters would hide evidence without improving safety.
The selected change keeps field reads and checked access available.
Unpublished consumers must migrate array indexing to named getters,
use storage initializers and handle unknown failures conservatively.

A new dimension would inherit an unlimited ceiling from the unlimited
initializer. Review its default, resource guarantees and consumer
migration explicitly before introducing one. Reopen this decision if a
consumer needs to enumerate all counters or construct output records.

## Verification

Compile independent consumers and all examples. Repeat the ordered
finding, resource, access and package tests on the changed surface.
