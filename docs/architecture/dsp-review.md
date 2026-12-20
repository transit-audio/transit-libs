# DSP extraction review · 2026-12-20

Start with **a single-sample f32 parameter smoother with a supplied
coefficient.** Gain, Trim and multiband controls already need it. Agree on
observable behavior before adding a crate. This review authorizes no import,
processor migration or release.

The review covers [Transit 3cef88b1](https://github.com/transit-audio/transit/tree/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates),
the implementations and production callers below, their file histories and
the existing tests. Paths are relative to `crates/`. The audit compared the
selected paths with their shared ancestor and traced later additions. A new
file date alone cannot establish independent authorship. No application was
built or changed. The numerical probe used Transit Libraries at `6090c38`.

## What the smoothers actually share

| Consumer and source | Preparation | State and timing |
| --- | --- | --- |
| [DSP Gain and Trim](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/dsp/src/plugins/utility.rs) using [util](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/dsp/src/util.rs#L22-L109) | 20 and 10 ms respectively. Native f32 exp. | One post-step value per frame shared across channels. Reset snaps to the target. [Legacy EQ](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/dsp/src/plugins/eq.rs#L255-L274) also uses a separate block advance. |
| [Multiband controls](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/multiband-dynamics/src/processor.rs#L487-L509) using [smooth](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/multiband-dynamics/src/smooth.rs) | Portable f32 exp. Level controls use 20 ms, crossover and Time glides use 30 ms. | Same per-sample update and settling rule. Detector, gain-change history, control schedule and linear mute ramps belong to the processor. |
| [Multiband attack and release](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/multiband-dynamics/src/processor.rs#L106-L117) | Portable f64 exp, with duration and rate widened before multiplication. | Separate reduction and boost states. The [timing test](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/multiband-dynamics/src/tests/timing.rs) requires 63.2% of the step within one sample of the specified time. |
| [Parametric EQ](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/parametric-eq/src/chain.rs#L94-L124) using [smooth](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/parametric-eq/src/smooth.rs) | f64 exp2 with log₂(e), 20 ms smoothing, 50 ms gain match. [Native with std, libm without it](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/parametric-eq/src/math.rs). | [Band updates](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/parametric-eq/src/band.rs#L127-L145) iterate individual steps until settled. Output and match gain step per sample. The wet ramp uses integer position. |

The intended one-pole decay is `a = exp(−1/n) = 2^(−log₂(e)/n)` for
`n = milliseconds × Hz / 1000`. After n samples the ideal residual is
1/e of the original distance. Below 0.001 samples these helpers select
zero. Finite arithmetic, earlier snapping and input policy affect the
actual trajectory. The f32 paths multiply milliseconds by 0.001 before
rate. EQ divides the product by 1,000. Equal real expressions need not
round alike. The choice of precision or exponential is not itself a defect.

### Coefficient probe

Windows x86-64 MSVC, Rust 1.99.1 release defaults, portable math 0.1.0,
libm 0.2.16. Cross 10, 20, 30, 50 and 350 ms with 44,100, 48,000,
88,200, 96,000, 192,000 and 384,000 Hz. Compare output bits at each
precision. These are arithmetic inputs, not a supported device range.

- For f32, calculate `n = (ms * 0.001) * Hz`. Native and portable
  `exp(-1 / n)` agreed in 30/30 cases on this host.
- For f64 compare portable exp using both orders above, portable exp2
  using the EQ order and native exp2 in that order. All four agreed in
  30/30 cases. This does not establish general or cross-platform parity.
- At 350 ms and 48 kHz the ideal n is 16,800. Recover the continuous time
  constant as `-1 / ln(a)` in f64. The f32 coefficient `0x3f7ffc19` gives
  16,793.51 samples. The f64 coefficient `0x3fefff832c5962ed` gives
  16,800.00. This estimates coefficient error only. It explains why
  narrowing the ballistics would put the one-sample requirement at risk.
  Neither result measures a rendered attack or a control's snap time.

### Proposed first contract

- The caller owns the current value, target and prepared coefficient. One step
  advances one frame and returns the new value. A target change preserves
  the current value. Changing the coefficient preserves both values.
  Snap sets the current value to the target. Reading the current value does not advance the state.
- For finite controls with representable differences, evaluate the target
  plus the scaled residual in f32, rounding subtraction, multiplication and
  addition separately. Preserve settled values. Land on the target when
  the absolute residual is at most `1e-6 × (1 + |target|)` or the step stalls.
  Ignore nonfinite retargets. Validate the initial value and coefficient
  before processing. Proposed coefficient domain is [0, 1), with zero
  requesting immediate arrival. Check whether rounding to one, signed
  zero or cancellation at zero requires explicit caller handling.
- No allocations, locks, math dependency or hidden clock. Callers prepare
  coefficients, choose units, apply channel policy and own reset timing.
  An empty buffer performs zero steps. Exclude block advance because DSP uses a
  rounded power with a documented short-block caveat, EQ repeats steps.
  Do not promise their equivalence. Keep linear ramps separate as well.
- Before adoption, independently generate traces for Gain, Trim and a
  multiband control. Compare every output bit, final state and settling
  sample across partitions, repeated retargets, stalls, snap and silence.
  Include zero and near-one coefficients, hostile inputs and signed zero.
  Test the domain limits above against actual callers. Record any intentional
  differences before accepting an API. Benchmark settled and moving paths
  separately against each caller. Revisit coefficient preparation only
  after measuring its impact on complete traces.

## Other candidates

| Priority | Evidence and proposed boundary | Gate |
| --- | --- | --- |
| 2 · Biquad processing | [Legacy EQ](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/dsp/src/plugins/eq.rs), [dynamics sidechain](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/dsp/src/plugins/dynamics.rs) and [reverb low cut](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/dsp/src/plugins/reverb.rs) use [transposed direct form II](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/dsp/src/biquad.rs#L119-L166). Propose one f32 section with supplied coefficients and two caller-owned memories. Changing coefficients retains state. Reset clears memory. | Pin impulse response, coefficient swaps, sample/block equality, feedback flushing at 1e−25 and nonfinite recovery. Keep host sample-rate fallback, filter design and serialized shapes separate. EQ's [f64 state-variable sections](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/parametric-eq/src/section.rs) have different state and arithmetic. |
| 3 · Integrated loudness | [Bounce](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/engine/src/io/bounce.rs) and [monitoring](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/playback/src/monitor_path.rs) consume [offline](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/dsp/src/meter.rs) and [live](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/dsp/src/loudness.rs) meters. Consider a shared energy accumulator and gated histogram after K weighting. | Require identical 100 ms sub-blocks, 400 ms windows, bin decisions, channel weighting and reset behavior. Fix storage before processing. Keep the offline floor versus live absent value in adapters. No evidence here for bundling true peak, peak or RMS. |
| Defer · Crossover | [Multiband](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/multiband-dynamics/src/processor.rs) uses a [three-way fourth-order Linkwitz–Riley split](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/multiband-dynamics/src/split.rs) with per-channel state and allpass compensation. | One confirmed consumer. Require a second matching need, then qualify summed magnitude and phase, moving cutoffs, cleared state and partition invariance. A two-stage [modulator filter](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/modulator/src/stmlib/filter.rs) alone does not establish the same contract. |
| Defer · Processors | [DSP manifest](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/dsp/Cargo.toml) declares both cores. [Multiband adapter](https://github.com/transit-audio/transit/blob/3cef88b10616522be6716e054b51ec5f6aa5e28a/crates/dsp/src/plugins/multiband.rs) invokes the multiband core. No direct `transit_parametric_eq` Rust use was found under `crates/`. The legacy EQ is a separate implementation. | Keep preparation, channel buffers, reset, automation, bypass transitions and state fingerprints in Transit. Multiband uses Transit math. Parametric EQ declares libm. Both use the state-record codec in tests. Require an independent external consumer and full render evidence before reconsidering either. |

## Source decisions

- The original DSP utility, biquad and offline meter trace to [755f02fc](https://github.com/transit-audio/transit/commit/755f02fc85d7bc33cd12bec23a10535a8f0474b3).
  The smoother's stall fix arrived in [c6da7eae](https://github.com/transit-audio/transit/commit/c6da7eae40dc2f8faae1780b471975eba13e3c3c). The original biquad
  body persists with a later testing extension. Offline K weighting also
  retains earlier implementation material. Do not import those files.
- Live loudness ([4292f008](https://github.com/transit-audio/transit/commit/4292f008a7611f291efcbae797b4e2d16ba62e29)) shares filters, histogram definitions and
  overlapping accumulation logic with the older meter. Treat both as
  adapted. A future implementation needs independent tests and fixtures.
- Multiband ([b2462a49](https://github.com/transit-audio/transit/commit/b2462a49e04599a149608c44f1548c85b364f485)) and EQ ([f8733429](https://github.com/transit-audio/transit/commit/f873342940b4c148c36ef4c5c18e8554f7ace542), [d6dd6a1b](https://github.com/transit-audio/transit/commit/d6dd6a1b99209fa673067c573c0f0c00f39d98dc)) appeared later.
  Both smoothing modules explicitly follow the earlier DSP behavior.
  Treat that behavior as a requirement to investigate. Independently
  design the implementation and tests from an approved contract.
  The later split and section files have distinct structures. This
  targeted review does not clear either full processor for copying.

Retain the original notices with the source and private evidence. No
implementation, test, fixture or extra dependency is imported by this review.
