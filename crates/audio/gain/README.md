# transit-audio-gain

Amplitude, decibel and stereo pan conversions with single-rounding gain output.

Levels at or below −144 dB and NaNs produce zero amplitude. The f32 conversion caps at +200 dB. Use +12, +24 or +48 dB for the capped f64 helpers. Above the silence floor, their narrowed output is faithfully rounded. The pan laws support 0, −3, −4.5 and −6 dB at center.

~~~rust
use transit_audio_gain::{db_to_gain, gain_to_db, pan_gains};

assert_eq!(db_to_gain(20.0), 10.0);
assert_eq!(gain_to_db(1.0), 0.0);
assert_eq!(pan_gains(-1.0, -3.0), (1.0, 0.0));
~~~

Requires Rust 1.90 or later. No standard library or heap is required in production. Use IEEE round-to-nearest with ties to even and gradual underflow.

Run `cargo test -p transit-audio-gain` and `cargo bench -p transit-audio-gain --bench gain` from the checkout. See [decisions](docs/adr/README.md) for compatibility details.

## Source and license

From [Transit math](https://github.com/transit-audio/transit/tree/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math).
Transit Libraries independently implemented the conversions, grid tests and
benchmarks against the Transit numerical contract and reference tables.

MIT OR Apache-2.0. See the packaged `NOTICE` file.
