# transit-audio-pan

Stateless stereo gains and speaker matrices. No samples, normalization,
smoothing or limiting. A coherent sum may exceed unity.

~~~rust
use transit_audio_pan::{balance, constant_power, Layout, Matrix};

assert_eq!(balance(0.25), (0.75, 1.0));
assert_eq!(constant_power(-1.0), (1.0, 0.0));
let fold = Matrix::new(Layout::FiveOne, Layout::Stereo).unwrap();
assert_eq!(fold.row(0).unwrap()[3], 0.0); // Drop LFE
assert_eq!(fold.coefficient(1, 1), Some(1.0));
~~~

The [contract](docs/adr/0001-contract.md) defines layout order and headroom.
Conversion between a generic surround pair and separate side and rear pairs
is pending. Construction returns an error for the entire conversion.
Constant power has a center of about −3.0103 dB per channel. Existing
calibrated gain laws are separate.
