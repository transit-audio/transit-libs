# 0024 · Single-channel audio history

Lookahead and modulated effects both need multiple reads of a causal
history with a single advance per input. Use a standalone, caller-backed
[delay line](../../crates/audio/delay/README.md) with no dependencies.
An integer tap is sufficient for fixed offsets. A separate linear tap
serves consumers that accept its frequency response.

A complete effect would impose routing, gain, latency and stability
decisions on unrelated users. A block interface would assume a particular
read and write order. Keep both outside this initial boundary. Allow
future measurement to justify a block interface.

The [package decision](../../crates/audio/delay/docs/adr/0001-contract.md)
defines age, startup, arithmetic and the single-precision cost decision.
Use the [numerical requirements](../architecture/numerics.md) on all
targets. No caller migration is implicit. Require independent qualification
before adoption. A slowdown against contiguous block copies disqualifies
that compensation use and warrants revisiting the block boundary.
