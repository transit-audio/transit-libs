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

For independent channels in separate equal-length buffers, pass the existing
filters to [planar processing](docs/adr/0002-planar.md). Filters may have
different coefficients. Serial stages still need to run in order.

~~~rust
use transit_audio_biquad::{Biquad, Coefficients};

let c = Coefficients::new([0.5, 0.5, 0.0], [0.0, 0.0]).unwrap();
let mut filters = [c; 4].map(Biquad::new);
let mut channels = [[1.0, 0.0]; 4];
let mut planes = channels.each_mut().map(|samples| samples.as_mut_slice());
assert!(Biquad::process_planar(&mut filters, &mut planes));
assert_eq!(channels, [[0.5, 0.5]; 4]);
~~~

Mismatched counts or lengths return false without changing samples or state.
Groups of four can use compiler vectorization. Remaining channels use
`process_block`. With clear state, this skips [leading positive zeros](docs/adr/0003-silence.md).
Any pending tail is processed from the first sample. No CPU extension is required.
Measure your block size and target.

Independently implemented from the [numerical contract](docs/adr/0001-contract.md).
Use round-to-nearest ties-to-even and gradual underflow. Run
`cargo test -p transit-audio-biquad --locked` in the workspace.

MIT OR Apache-2.0. See the packaged `NOTICE` file.

Use process_block_with_report for [per-block cleanup counts](docs/adr/0004-observe.md).
