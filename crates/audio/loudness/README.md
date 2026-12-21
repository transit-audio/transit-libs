# transit-audio-loudness

Gated integrated loudness from K-weighted audio frames. Safe, allocation-free `no_std` Rust 1.90.

~~~rust
use transit_audio_loudness::Integrated;

let mut meter = Integrated::new(48_000, [1.0, 1.0]).unwrap();
for _ in 0..19_200 {
    meter.push(&[0.5, 0.5]);
}
assert_eq!(meter.gated_blocks(), 1);
assert!((meter.integrated_lufs().unwrap() + 3.7013).abs() < 0.0001);
assert!(meter.reset_with_weights([1.0, 0.0]));
assert_eq!(meter.integrated_lufs(), None);
assert!(!meter.reset_with_weights([1.0, f32::NAN]));
~~~

Supply already K-weighted samples. Choose energy weights for the channel
layout. For example, use `[1.0, 1.0, 1.0, 0.0, 1.41, 1.41]` for L, R, C,
LFE, Ls, Rs. Nonfinite samples contribute zero. Each 400 ms window advances
by 100 ms. No partial window is emitted at the end.

Read at display cadence or cache the result by `gated_blocks()` within
one measurement. Invalidate the cache after any successful reset or meter
replacement. Cache `None` too. The count tracks the absolute gate only.
The relative gate uses 0.05 LU bin centers. If it reaches or exceeds the
highest center (about +19.975 LUFS), even a positive count gives `None`.
This can happen when the loudness of the accepted blocks' mean energy
reaches about +29.975 LUFS.

At capacities above eight, the meter skips trailing zero-weight lanes
during sample accumulation.
Interior zero weights retain their place in channel order. A frame with
no weighted lanes still advances time. See the [proof](docs/adr/0004-weighted-prefix.md).

On a layout change, reset the upstream filters and call
[`reset_with_weights`](docs/adr/0003-weight-reset.md) with finite,
nonnegative weights. Set unused channels to zero weight. Success clears
all history even for identical weights. Failure returns `false` and leaves
the entire measurement intact. Use `reset()` to keep the current weights.
Both successful resets clear 1,800 bins in place without allocation.
Construct a new meter for a different sample rate or channel capacity.

The compiler can process [independent channel energies](docs/adr/0002-channel-energy.md)
in parallel. Each sum keeps its original frame order.

Allow at least 28,800 bytes for histogram storage alone. Check the size of
`Integrated<N>` for the target and prepare outside the callback. Avoid
construction or large moves on a small stack. The only direct dependency is
`transit-math-portable` for the reproducible base-10 logarithm.

Independently implemented from the [numerical contract](docs/adr/0001-contract.md).
Use round-to-nearest ties-to-even and gradual underflow. Run
`cargo test -p transit-audio-loudness --locked` in the workspace.

MIT OR Apache-2.0. See the packaged `NOTICE` file.
