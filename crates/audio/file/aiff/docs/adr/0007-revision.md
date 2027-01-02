# 0007 · Bind reads to source revisions

Amend [inspection and reading](0001-contract.md) and [source reports](0005-source-report.md).
Reusing offsets after the underlying file changes can silently deliver different
samples. A length check cannot distinguish same-size replacements. Require
identity on every input as in WAVE. Do not add a container dependency or
an unchecked convenience path.

The caller supplies an opaque `Revision(pub u64)`. Equal values must describe
the same immutable source revision throughout inspection and access. Bind the
inspector at creation. Keep the identity private in each layout and expose
it through `revision()`. Check it when opening a reader and on each seek.
Pass a `Window { revision, at, bytes }` to inspection and both read methods.
The token travels with the returned bytes, including cache hits. Keep the
physical EOF flag separate.

Check identity first. Return `Error::Stale` (wrapped in `ReadError::Input`
for reads) before charging usage, clearing reports, changing progress,
mutating storage or processing any input. A stale window leaves an existing
partial frame available for a matching continuation. If the source changed,
discard the reader and layout and inspect again. A reused token cannot
detect a replacement. The adapter owns that guarantee.

Migrate all callers together before adoption. Add the revision first at
inspector creation, after layout at reader creation and before the frame
at seek. Replace each offset and slice pair with a window. Rename the
per-call output count to `produced_frames`. Advance sample indices by
that count times channels. Keep matching-input accounting, bits, allocation
and error order unchanged.

Require stale precedence, split-header and split-frame retry tests, both
read paths and the existing format sweeps. Reopen for a demonstrated need
for mutable sources or shared identity across formats.

For this change the implementation author received this contract and
the three existing library modules. A separate test author received the
contract and prior public documentation and signatures. Review of their
recorded commands and file changes found only packet access and edits
in their separate work areas. This was instruction-based isolation on
a shared host. Integration migrated existing callers and checked builds.
