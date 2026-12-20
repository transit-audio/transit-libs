# 0013 · Pinned commits for controlled adoption

Amends the release requirement in [0005](0005-extraction.md).

Adoption evidence needs a real consumer, while publication stays on hold
under [0003](0003-releases.md). Waiting for a release would leave every
package unproven downstream. A downstream consumer may replace its original
implementation with a package taken as a Git dependency on this repository
pinned to a full 40-character commit SHA reachable from main.
No branch, tag, abbreviated SHA, path dependency or sibling checkout.
The pinned commit must have passed the repository checks.

Nothing else is relaxed. Provenance under [0007](0007-source-credit.md),
the [numerical contract](../architecture/numerics.md), reconciliation under
0005 and [consumer verification](0004-verification.md) apply to a pinned
commit exactly as to a release. Moving a pin is a dependency update: record
both revisions, review the delta and repeat parity in the consumer.

Begin with one foundational package, [signed PCM](0012-pcm.md). Prove the
complete downstream process (dependency and license checks, parity against
the original, callback cost, deletion of the duplicate) before migrating
another consumer. Record the outcome in the package review.

Alternatives were waiting for publication, relying on a local checkout
whose contents can change, and copying sources into the consumer.
The last option duplicates implementations. Internal development paths
remain governed by [0002](0002-dependencies.md). This decision does not authorize
publication. Reopen when publication is approved, then move consumers to
registry versions, or if a pinned commit cannot be reproduced.
