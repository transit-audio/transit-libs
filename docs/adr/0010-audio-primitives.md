# 0010 · Independent audio primitives

The [consumer audit](../architecture/dsp-review.md) identified three shared
operations. Keep their states independent and extend [0002](0002-dependencies.md)
with two dependency-free packages and one edge from `transit-audio-loudness`
to `transit-math-portable` for reproducible logarithms. No new third-party,
optional, build or test dependency. Follow [0007](0007-source-credit.md)
with original licenses, notice and a packaged contract for each.

1. [Smoothing](../../crates/audio/smoothing/docs/adr/0001-contract.md) for Gain,
   Trim and multiband controls.
2. [Biquad](../../crates/audio/biquad/docs/adr/0001-contract.md) for legacy EQ,
   dynamics sidechain and reverb.
3. [Loudness](../../crates/audio/loudness/docs/adr/0001-contract.md) after
   K weighting for monitoring and bounce.

Combining these would give simple per-sample operations an unrelated
dependency and couple their versions. Keep coefficients, filter design,
channel layout, K weighting and host policy with callers. Use separate
implementation and qualification from the contracts. No source imports.
Keep [numerical](../architecture/numerics.md) and packaged consumer checks.
Each library is safe, allocation-free and no_std. Prepare storage outside
the callback. No application adoption or package release follows. Revisit
if a second usage requires different arithmetic, state or resources.
