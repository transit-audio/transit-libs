# 0015 · Finite sample peak

Both a live strip meter and offline normalization need a maximum over
finite magnitudes. Neither operation needs frequency weighting, a sample
rate or meter history. A separate no_std package, transit-audio-peak,
keeps logarithms and policy out of both paths. It has no dependencies of
any kind. Extend [0002](0002-dependencies.md) and apply the packaged
contract and notice checks of [0007](0007-source-credit.md).

The input implementations predate this work. Use their observed behavior
as the [contract](../../crates/audio/peak/docs/adr/0001-contract.md).
Implement the reduction independently with integer magnitude ordering.
Test it against floating-point comparisons. No application code, fixtures
or tables enter the package. A gain method would pull in portable math,
and a general meter would impose unrelated state and layout decisions.

Before adoption compare real strip buffers, offline per-channel and
linked normalization, and timing on the consumer's targets. Follow
[0013](0013-pinned-adoption.md). Reopen if a caller needs a different
nonfinite policy, positions or inter-sample peaks. No adoption or release.
