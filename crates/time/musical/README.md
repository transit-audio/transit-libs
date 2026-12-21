# transit-time-musical

Prepare an immutable mapping between signed musical ticks and audio
frames. A tick is 1/960 quarter note. Use the first eligible frame for
a transition, and nearest for placing an event.

~~~rust
use transit_time_musical::{Change, Frame, PreparedMap, Tempo, Tick};
let changes = [
    Change { tick: Tick(0), tempo: Tempo::Binary64(159.0) },
    Change { tick: Tick(53), tempo: Tempo::Hundredths(12_000) },
];
let map = PreparedMap::prepare(48_000, &changes).unwrap();
assert_eq!(map.frame_at(Tick(53)).unwrap().at_or_after, Frame(1000));
assert_eq!(map.active_change(Frame(999)).unwrap(), 0);
assert_eq!(map.active_change(Frame(1000)).unwrap(), 1);
assert_eq!(map.tick_at(Frame(1000)).unwrap().at_or_before, Tick(53));
~~~

Use Binary64 for untagged legacy values. Preserve original MIDI periods
and authored hundredths when known. Do not pre-round fractional input.
Prepare and retire tables outside audio processing. Publish one complete
revision through the caller's own synchronization. This no_std library
uses alloc for preparation and has no Cargo dependencies.

## Choose the conversion

| Need | Operation | Cost |
| --- | --- | --- |
| Event placement | `fractional_frame`, `frame_at_pulse` or `fractional_tick`, then `nearest` | One search, no allocation |
| Fractional view | `as_f64`, tick `as_pulses`, or `end.difference(start)` | Fixed integer work |
| Continue playback across revisions | `old.reanchor(&new, base, remainder)` | Two pinned maps, no allocation |
| Place one stored frame exactly | `old.place_in(&new, frame, should_cancel)` | Off-thread, may allocate |
| Move many stored frames | `Retime::prepare(&old, &new, should_cancel)`, then `place` | Prepare and drop off-thread, no per-position allocation |

~~~rust
use transit_time_musical::{Change, Frame, PreparedMap, Retime, Tempo, Tick};
let map = |b| PreparedMap::prepare_extended(
    48_000, &[Change { tick: Tick(0), tempo: Tempo::Binary64(b) }], || false
).unwrap();
let old = map(135.0);
let new = map(120.0);
let end = old.frame_at_pulse(9.0 / 128.0).unwrap();
assert_eq!(end.as_f64(), 62.5);
assert_eq!(end.nearest(), Frame(63));
assert_eq!(old.reanchor(&new, Frame(62), 0.5).unwrap().as_f64(), 70.3125);
let edit = Retime::prepare(&old, &new, || false).unwrap();
assert_eq!(edit.place(Frame(60)).unwrap(), Frame(68));
~~~

Use the same sample rate across revisions. Keep integer and fractional
parts separate on live ingress. Never round a view to decide eligibility
or final placement. A live estimate has no exact placement method.
For follower comparisons use the same pulse value for wrap and span.

The original constructor accepts 1–10,001 starts. Extended preparation
allows up to 98,304 with an independent work limit. A failed operation
returns no partial result. Retain the previous revision on failure.
Review the [integer](docs/adr/0001-contract.md) and
[fractional](docs/adr/0002-fractional.md) guarantees and [notice](NOTICE).
Licensed under MIT OR Apache-2.0.
