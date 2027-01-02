# Audio decisions

Amplitude conventions belong here because amplitude and power ratios use
different decibel factors. [Speaker coefficients](0002-pan.md) separates
layout conversion from the existing calibrated gain functions.

See [gain and pan rounding](../../gain/docs/adr/0001-gain-and-pan.md)
and the [original decision](../../../math/docs/adr/0002-gain-and-pan.md).

[Caller-owned sinc tables](0001-reader.md) covers fractional audio reads.

[Independent audio primitives](../../../../docs/adr/0010-audio-primitives.md)
defines the separate [smoothing](../../smoothing/docs/adr/0001-contract.md),
[biquad](../../biquad/docs/adr/0001-contract.md) and
[loudness](../../loudness/docs/adr/0001-contract.md) contracts.

[PCM conversion](../../pcm/docs/adr/0001-contract.md) covers single signed samples.
[Sample history](../../delay/docs/adr/0001-contract.md) defines integer and fractional delay taps.
[Finite sample peak](../../peak/docs/adr/0001-contract.md) covers unweighted sample magnitudes.
[AIFF interchange](../../../../docs/adr/0021-aiff.md) covers file inspection and export.

[Source observations](../../../../docs/adr/0023-source-observations.md) permits AIFF to use the PCM report.
[Native FLAC](../../../../docs/adr/0031-flac.md) covers frame decoding.
[WAVE inspection](../../../../docs/adr/0025-wav.md) covers evidence and encoded frames.
