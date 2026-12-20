# transit-audio-smoothing

Single-sample smoothing with caller-supplied decay. Safe, allocation-free `no_std` Rust 1.90.

~~~rust
use transit_audio_smoothing::Smoother;

let mut gain = Smoother::new(0.0, 0.5).unwrap();
assert!(gain.set_target(1.0));
assert_eq!(gain.step(), 0.5);
assert_eq!(gain.step(), 0.75);
gain.snap();
assert!(gain.is_settled());
~~~

Advance once per frame and share the value across channels. Choose units
and prepare the coefficient in the caller. Zero requests immediate arrival
on the next step. Coefficients must be finite in [0, 1). A rejected update
leaves the previous state intact. The snap rule is for parameter movement,
not attack or release timing. No block approximation is used.

Independently implemented from the [numerical contract](docs/adr/0001-contract.md).
Use round-to-nearest ties-to-even and gradual underflow. Run
`cargo test -p transit-audio-smoothing --locked` in the workspace.

MIT OR Apache-2.0. See the packaged `NOTICE` file.
