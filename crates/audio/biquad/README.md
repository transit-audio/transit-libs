# transit-audio-biquad

Stateful f32 biquad processing with normalized coefficients. Safe, allocation-free `no_std` Rust 1.90.

~~~rust
use transit_audio_biquad::{Biquad, Coefficients};

let taps = Coefficients::new([0.5, 0.5, 0.0], [0.0, 0.0]).unwrap();
let mut filter = Biquad::new(taps);
let mut impulse = [1.0, 0.0, 0.0];
filter.process_block(&mut impulse);
assert_eq!(impulse, [0.5, 0.5, 0.0]);
~~~

Use one section per channel. Normalize by a0 before construction. Supply
denominator coefficients a1 and a2 with their original signs. The section
subtracts feedback. Finite coefficients are required. The caller checks
stability. Replacing coefficients preserves memory. Reset clears it.
Nonfinite output clears both memories and returns zero.

Independently implemented from the [numerical contract](docs/adr/0001-contract.md).
Use round-to-nearest ties-to-even and gradual underflow. Run
`cargo test -p transit-audio-biquad --locked` in the workspace.

MIT OR Apache-2.0. See the packaged `NOTICE` file.
