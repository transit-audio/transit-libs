# Audio

Use `transit_audio_gain` for amplitude ratios, decibels and pan laws.
The caller chooses level limits. No mixer, device, FFT or project data is required.

Use [transit-audio-resample](resample/README.md) for fractional frame reads.
The caller owns the tables, stream position and source boundaries.

- [Finite sample peak](peak/README.md)
- [Signed little-endian PCM conversion](pcm/README.md)
- [Single-sample smoothing with caller-supplied decay](smoothing/README.md)
- [Stateful f32 biquad processing with normalized coefficients](biquad/README.md)
- [Gated integrated loudness from K-weighted audio frames](loudness/README.md)

See the [audio decisions](docs/adr/README.md).
