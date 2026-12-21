# 0020 · Device frame and host time measurement

## Decision

Extend [0002](0002-dependencies.md) with `transit-time-device-clock`.
Use a dependency-free, safe, fixed-storage `no_std` package in the time
domain. It accepts observations from callers and never reads a system
clock. Keep musical time and physical timecode independent of it.
Adopt the [measurement contract](../../crates/time/device-clock/docs/adr/0001-contract.md).

## Evidence and alternatives

At [Transit e55aa592](https://github.com/transit-audio/transit/tree/e55aa59239922aa266e525bff02ae33d9a890671/crates/playback/src),
`player/audio/render.rs` and `player/audio/transport.rs` convert output
ordinals to host timestamps. Recording needs the output latch time and
the raw capture observations. A map can also serve a standalone client
aligning timestamped events to device frames. Neither use needs the
backend adapter, observation queue or transport in the library.

Keep the rate-only estimator in `system_audio_rate.rs` separate.
A fixed 3 ms arrival delay at 48 kHz leaves slope unchanged yet displaces
events by 144 frames. The rate ratio cannot establish absolute placement.
The median capture phase in `record/start/observed/` and follow rate in
`player/audio/follow.rs` also serve different contracts. Sharing one
estimator would change which observations survive a restart.

## Migration and evidence required

1. Freeze application placement replays before implementing the library.
   Compare [Transit 0.8.0](https://github.com/transit-audio/transit/tree/bfe05d5f88da9f1fe29c06feeb2dce4624efa7d8)
   and the consumer revision. Preserve differing baselines separately.
   The reviewed `crates/playback/src/device_clock.rs` and
   `crates/audio-backend/src/time.rs` are unchanged between that release
   and e55aa592. This source comparison does not establish placement parity.
2. Implement independently. Apply [0007](0007-source-credit.md) to source,
   test data and archives. Keep private traces outside the package. No
   checkout of the application may be needed for ordinary verification.
3. Require independent review, numerical and allocation evidence, native
   x86-64 and ARM64 execution, and [consumer checks](0004-verification.md).
   Record first divergence by trace, step, stream and field. Measure fitting
   and callback costs separately, including full-window recovery.
4. Gate [pinned adoption](0013-pinned-adoption.md) on unchanged application
   decisions. Pin before draining. Preserve raw ordering, overflow, invalid
   stamps and breaks. Compare latch time, evidence, wait or fallback,
   placement sample, reference, calibration and quality exactly. Include
   valid heard takes, delayed drains, restarts, independent drift, long
   callbacks, punch and cycle boundaries and refits after commit.

Reopen for new observation semantics, different fit or outlier rules,
longer validity, changed arithmetic, dependencies or resource limits.
Any changes to fallback and take labels belong to the application.
Approval covers extraction only. Publication remains on hold.
