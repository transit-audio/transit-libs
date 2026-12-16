# Audio

Use `transit_audio_gain` for amplitude ratios, decibels and pan laws.
The caller chooses level limits. No mixer, device, FFT or project data is required.

Use [transit-audio-resample](resample/README.md) for fractional frame reads.
The caller owns the tables, stream position and source boundaries.

See the [audio decisions](docs/adr/README.md).
