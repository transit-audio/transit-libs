# API and extraction review · 2026-12-15

This initial review covered the first three packages. Keep them separate.
The two original production paths are FFT → portable and gain → portable. The only external production dependency is libm. Callers
can use gain without bringing in a transform, a mixer or any device settings.
The [upstream comparison](../migrations/2026-12-15.md) found no reason to
expand these boundaries. This review proposes follow-up work. It changes no
decision or compatibility guarantee.

## Before promising compatibility

| Package | Exposure | Recommendation |
| --- | --- | --- |
| [Portable](../../crates/math/portable/docs/adr/0001-portable-arithmetic.md) | The exact libm pin constrains versions. Another dependency can enable additional backend features. The isolated consumer exercises default and arch only. | Record the resolved feature graph in the adopting application. If it differs, rerun the same bit tables in that graph before claiming parity. Keep measured accuracy tied to the reference inputs. |
| [FFT](../../crates/math/fft/src/lib.rs) | Sealing `Float` limits implementations, but callers can use `HALF`, `from_f64` and `recip_len`. They can also match all three `FftError` variants exhaustively. | Count those members and patterns in compatibility reviews. Retain the existing API for migration. Check `is_supported(n)` before allocating from `twiddle_len(n)`. The latter simply divides by two, so even 257 yields 128. |
| [Gain](../../crates/audio/gain/docs/adr/0001-gain-and-pan.md) | At −144 dB the result is zero although the exact exponential is positive. The debug assertion checks finiteness and an upper limit, so it also accepts unqualified caps such as +30 dB. | The corrected docs separate silence from faithful rounding. Validate caller settings before processing. Only +12, +24 and +48 dB qualify for double-input narrowing. Keep named limits in the caller. |

The current policy check pins every initial version to 0.1.0 and the portable
requirement to `^0.1.0`. Before the first independent version bump, update
[the check](../../tools/check.py) and exercise a mixed-version consumer.
For example, a gain patch must leave the FFT version alone.

## Current priorities · 2026-12-20

The [reader](../adr/0006-resample.md) and [timecode](../adr/0009-timecode.md)
are in the workspace alongside the [three audio primitives](../adr/0010-audio-primitives.md).
See the [consumer audit](dsp-review.md) and [qualification results](../migrations/dsp-qualification.md).

The [PCM and pitch review](pcm-review.md) identifies a shared signed PCM
contract for two adapters. Keep pitch conversion under investigation.

The [next review](primitive-review.md) qualifies MIDI note text and finite
sample peak for library testing. Musical-time rounding needs a consumer
decision before extraction. RMS and true peak remain with their callers.
The [FFT experiment](../migrations/fft-performance.md) needs cross-target
qualification before a production change.

After Transit 0.8.0, start with signed PCM in one adapter under
[ADR 0013](../adr/0013-pinned-adoption.md). Record parity, callback cost
and removal of the duplicate before moving to another consumer.
For later Gain and Trim smoothing trials, retain each caller's coefficient
calculation and block policy.
Measure the biquad in its actual filter chain before switching. The
[SIMD study](../migrations/simd-feasibility.md) led to
[planar filtering and channel energy measurements](../migrations/channel-processing.md).
For loudness,
check the K-weighting boundary, channel weights and missing-reading policy
in both monitoring and bounce.

Defer the three-way crossover until a second matching consumer appears.
Keep complete processors and the state-record test codec with Transit.
Application migration and package publication remain separate decisions.

## Original candidate order

The [reader](../adr/0006-resample.md) and [timecode](../adr/0009-timecode.md)
now have separate decisions. The original priorities follow.

Source paths below refer to [Transit at the reviewed commit](https://github.com/transit-audio/transit/tree/bb7ccf56619dc34f5ad1c6dfa6c91591b1712aed/crates).

1. **Design the fractional resampler first.** Both `model/src/disk/read.rs`
   and `playback/src/band_limited.rs` consume it. Its production math needs
   only portable `f64::{sin, sqrt, floor, ceil}`. The allocation probe depends
   on Transit RT in tests only. Use a standalone probe and demonstrate an
   independent consumer reading from a slice before adding a package.
2. **[Evaluate sample and timecode conversion independently](../migrations/timecode.md).** Inspect
   `time/src/timecode.rs` separately from tempo maps, grid snapping, display
   and session serialization. The current crate brings serde and thiserror.
   Require a second use case, rate and overflow rules, negative-position tests
   and drop-frame boundary vectors before choosing an API. No dependency on
   resampling is apparent.
3. **Defer complete processors.** Multiband dynamics uses portable operations
   through its math wrapper. Parametric EQ currently uses libm directly.
   Review arithmetic parity, state, reset and block behavior before moving either.
   Keep the dependency-free `state-record` test codec with Transit until a
   separate consumer needs that format. Neither processor blocks resampling.

## First resampler design question

Who owns the roughly 64 KiB coefficient and delta tables? Transit builds two
boxed slices and offers a process-wide `OnceLock` under its default std feature.
Disabling std still requires alloc. Start the design with caller-owned storage
prepared off the audio thread. Compare that with retaining the allocated
constructor. Account for initialization, storage lifetime and disposal in the
owning ADR before implementation.

Capture the original table bits and outputs first. Verify integer and fractional
positions, zero extension, chunk boundaries, rate changes around 1 and the
1,024-tap limit at 32. Preserve ascending f32 accumulation. Reuse the upstream
exactness, acceptance, streaming and realtime cases. Measure alias rejection
and check for allocations and frees during reads. Keep clip regions, transport
and stream scheduling with callers.
