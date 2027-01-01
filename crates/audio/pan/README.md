# transit-audio-pan

Stateless stereo gains and speaker matrices. No samples, normalization,
smoothing or limiting. A coherent sum may exceed unity.

~~~rust
use transit_audio_pan::{balance, constant_power, exact_center, Attenuation, Layout, Matrix};

assert_eq!(balance(0.25), (0.75, 1.0));
assert_eq!(constant_power(-1.0), (1.0, 0.0));
assert_eq!(exact_center(0.0, Attenuation::Db3).0.to_bits(), 0x3f353bef);
let fold = Matrix::new(Layout::FiveOne, Layout::Stereo);
assert_eq!(fold.row(0).unwrap()[3], 0.0); // Drop LFE
assert_eq!(fold.coefficient(1, 1), Some(1.0));
let gain = fold.headroom(0).unwrap();
assert!(gain.coherent > 2.4 && gain.incoherent_rms < 1.42);
~~~

The [contract](docs/adr/0001-contract.md) defines layout order and headroom.
Constant power has a center of about −3.0103 dB per channel. For 3, 4.5
or 6 dB use [exact center](docs/adr/0002-calibration.md). Migrate an entire
signal path together. Two equal, in-phase side and rear inputs fold to
twice the amplitude (+6.02 dB) in a generic surround. Query each destination
before choosing headroom. Incoherent RMS gain cannot bound an individual peak.

For the stored coefficients the coherent sum is exact in binary64 and
the uncorrelated RMS gain is correctly rounded. Both reach their maximum
on 9.0.6 and 9.1.6 to mono, about 8.83× coherent and 2.35× RMS.
The [layout policy](docs/adr/0003-layout-growth.md) explains these bounds
and how to handle future speakers. Use `MAX_CHANNELS` for both dimensions
of a whole-table copy.
