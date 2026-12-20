# 0005 · Extraction and reconciliation

[0007](0007-source-credit.md) supersedes public retention of captures.

A combined rewrite obscures numerical drift. Capture the recorded Transit tree
byte for byte in a separate commit outside workspace members and archives.
Keep hashes, notices and source mappings. Separate package moves and harness
adaptations from behavioral changes. Verify parity and remove the temporary
capture, retaining Git history and the [migration record](../migrations/transit-math.md).

Reconcile again before downstream adoption. Only released dependencies, or
commits pinned under [0013](0013-pinned-adoption.md), may replace the original.
A temporary downstream re-export facade may preserve paths.
Reopen on upstream numerical drift or any need for duplicate implementations.
