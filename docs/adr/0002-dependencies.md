# 0002 · Dependency direction

A trigonometry consumer should never resolve a transform or audio library.
Allow only the following initial production edges.

| Package | Direct dependency |
| --- | --- |
| transit-math-portable | libm =0.2.16 with defaults |
| transit-math-fft | transit-math-portable |
| transit-audio-gain | transit-math-portable |

Use a compatible registry version alongside internal development paths.
Keep tools private. Optional features must obey the same direction. Build
dependencies require explicit review for host-dependent behavior. Inspect
resolved graphs across targets and features, including unified backend features.
Reopen before adding an edge or changing a feature that affects resolution.

[0006](0006-resample.md) adds the audio reader's portable dependency.
[0009](0009-timecode.md) adds timecode with no dependencies.
[0010](0010-audio-primitives.md) adds smoothing and biquad with no
dependencies and loudness with a single edge to portable.
[0012](0012-pcm.md) adds PCM with no dependencies.
[0014](0014-midi-notes.md) and [0015](0015-sample-peak.md) add independent
MIDI note text and sample peak packages with no dependencies.
[0016](0016-musical-time.md) adds musical time with off-thread storage via alloc and no Cargo dependencies.
[0020](0020-device-clock.md) permits device clock measurement with no dependencies.
[0021](0021-aiff.md) permits AIFF interchange with no dependencies.
[0028](0028-bounded-publication.md) permits realtime publication with no dependencies.
