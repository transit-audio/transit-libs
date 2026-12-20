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
meter.reset();
assert_eq!(meter.integrated_lufs(), None);
~~~

Supply already K-weighted samples. Choose energy weights for the channel
layout. For example, use `[1.0, 1.0, 1.0, 0.0, 1.41, 1.41]` for L, R, C,
LFE, Ls, Rs. Recreate the meter on a layout or rate change. Nonfinite
samples contribute zero. Each 400 ms window advances by 100 ms. No partial
window is emitted at the end. The relative gate uses 0.05 LU bin centers.
Read at display cadence. A missing estimate is `None`.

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
