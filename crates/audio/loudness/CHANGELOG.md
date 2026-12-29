# Changelog

## Unreleased

Added raw-frame programme loudness measurement, an exact live meter with
up to 24 hours of history, and an 8x inter-sample peak estimate. Before
release the peak field was renamed to `PeakValue::estimate_dbfs` with
type `InterSamplePeakEstimateDbfs` to make the estimate explicit.

The regression suite includes
the channel-role and threshold fixtures reported by Will Ren (GitHub willren5)
in [#996](https://github.com/transit-audio/transit/issues/996) and
[#998](https://github.com/transit-audio/transit/issues/998).
