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

Validate settings once before processing. The cap check covers the numerical
domain. The accuracy qualification above still applies only to the listed caps.

~~~rust
use transit_audio_gain::{checked_cap, checked_pan_law, db_to_gain_f64, pan_gains};
let cap = checked_cap(24.0).unwrap();
let law = checked_pan_law(-3.0).unwrap();
assert_eq!(db_to_gain_f64(20.0, cap), 10.0);
assert_eq!(pan_gains(1.0, law), (0.0, 1.0));
~~~

Check settings before raw conversion can map a NaN to center or silence.
Translate mute and top-of-travel sentinels before validation. Raw conversion
maps negative infinity to zero gain, but the check rejects both infinities
because it cannot distinguish a sentinel from a fault. If your policy clamps
out-of-range values, clamp before checking and preserve NaN for rejection.
Finite levels still use the usual floor and cap.

~~~rust
use transit_audio_gain::{checked_level_db, checked_pan_position};
assert_eq!(checked_pan_position(-1.0), Some(-1.0));
assert_eq!(checked_pan_position(f32::NAN), None);
assert_eq!(checked_level_db(-160.0), Some(-160.0));
assert_eq!(checked_level_db(f64::NAN), None);
~~~
