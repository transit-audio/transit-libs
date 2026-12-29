# 0001 · Integrated loudness after K weighting

Bounce and live monitoring need the same gated integrated value. Keep
K weighting, layout mapping, raw input sanitization, true peak, display
floors and channel-change policy outside. A frame contains one already
K-weighted f32 sample per channel. A new layout requires a fresh measurement.

`Integrated<const N: usize>::new(hz: u32, weights: [f32; N]) -> Option<Self>`
accepts 1 through 64 channels, 1,000 through 1,536,000 Hz inclusive and
finite nonnegative energy weights. Allocate no heap. Store the histogram
inside caller-owned state. Document its size. Prepare outside the callback.
`push(&[f32; N])` consumes one frame. `reset()` clears all partial and
completed history, retaining configuration. `gated_blocks() -> u64` counts
absolute-gate passes. `integrated_lufs() -> Option<f32>` is read-only.
No estimate until at least one block survives both gates.

- Each sub-block has the nearest integer to Hz/10 frames, ties upward.
  For each channel sum squares in time order in f64 after widening samples.
  Nonfinite input contributes zero energy. Multiply each channel sum by
  its widened weight, divide by sub-block length, then add in channel order.
- From the fourth sub-block onward, take the mean of the last four,
  summed newest first, every sub-block. Discard no pending samples on reads.
  LUFS is −0.691 + 10 × portable f64 log10(mean energy), narrowed once
  to f32. Energy at or below 1e−20 is below all relevant gates.
- Only LUFS strictly above −70 contributes. Sort into 1,800 bins by
  truncating (LUFS + 70) / 0.05 in f32, clamped to the last bin. Keep
  counts and actual f64 energy sums, never quantize the energy. Freeze
  history on reaching u64::MAX accepted blocks. Sum bins in ascending
  order for each pass. The relative gate is LUFS of the accepted mean
  energy minus 10 in f32. Retain bins whose f32 center
  −70 + (index + 0.5) × 0.05 is strictly above it. Return LUFS of their
  mean energy, or None if none remain. No fusion or reassociation.

Only an accepted block changes the histogram during a measurement, and
each such change increments the count. The reading depends solely on
these inputs. Callers may cache the reading by count within a measurement,
including at saturation. Discard the cache when a new measurement starts.

A complete list of blocks would grow without bound. Histogram gating
intentionally approximates the relative decision at bin centers. Keep
both consumers on the same grid. Verify edge decisions, fixed storage,
weighting, reset and long streams before adoption. Reopen if actual
consumers require different windows, storage or exact per-block gating.

[0003](0003-weight-reset.md) adds a way to start a fresh measurement
with new weights in the existing storage.

[0004](0004-weighted-prefix.md) permits omitting unobservable trailing sums.

[0005](0005-exact.md) adds separate offline individual-block gating.

[0006](0006-measurement.md) adds a separate unweighted input profile.
