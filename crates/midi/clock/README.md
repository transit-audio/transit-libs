# transit-midi-clock

Estimate the period of 24 MIDI Clock pulses per quarter note from one source. Pass monotonic receipts in nanoseconds and preserve missing pulse ordinals. The caller drains pending receipts before evaluating silence. It owns transport, display smoothing and the decision to act on loss.

```rust
use transit_midi_clock::{Estimator, Settings};

let settings = Settings::new(12, 1_250_000, None).unwrap();
let mut clock = Estimator::new(7, settings);
clock.pulse(7, 10, 0).unwrap();
clock.pulse(7, 11, 20_000_000).unwrap();
let view = clock.snapshot();
assert_eq!(view.bpm(20_000_000), Some(125.0));
assert!(view.lost(500_000_001));
```

The example demonstrates arithmetic. Select settings against measured arrivals and independent timing truth. See the [contract](docs/adr/0001-contract.md).
