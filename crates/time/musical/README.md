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

## Off-thread cost

Use [caller budgets](docs/adr/0003-resources.md) when admitting input.
All constructors now accept any nonempty representable map. Existing
wrappers impose **no implicit work or byte limits**. Before upgrading,
replace any reliance on the previous limits with explicit allowances.
Retain the previous revision on failure. Handle the new ByteLimit
variant separately from WorkLimit and storage failure.

~~~rust
use transit_time_musical::{Change, Estimate, PreparedMap, Resources, Tempo, Tick};
let events = [Change { tick: Tick(0), tempo: Tempo::Micros(500_000) }];
let estimate = Estimate::map(&events).unwrap();
assert_eq!(estimate.scratch, 0);
let mut budget = Resources {
    bytes: Some(estimate.rows),
    visits: Some(events.len() as u128),
    ..Resources::default()
};
let result = PreparedMap::prepare_with(48_000, &events, &mut budget, || false);
assert_eq!(budget.usage.peak_bytes, estimate.rows);
assert!(result.is_ok());
~~~

Use Estimate::placement and Estimate::retime with the original two
start counts before place_in_with or Retime::prepare_with. Budget
usage resets per call. A visit counts one processed row or one scanned
wide digit. Fixed work, lookup comparisons and cancellation polls are
excluded. Cancellation can wait for a whole limb scan. Payload bytes
exclude the input, pinned maps, allocator overhead and stack.

For n starts, map preparation takes linear space and usually linear
work. All-MIDI input guarantees linear preparation. For other maps
replay is possible only when the accumulated denominator no longer
fits the small representation and a decision remains uncertain.
A late tie alone can trigger quadratic work. For two maps use n
equal to the sum of their sizes. Isolated placement normally needs
two searches. Bulk preparation searches per union knot. Both can
replay with quadratic worst-case work and linear scratch. Budget
refusal never substitutes an approximation.

Review the [integer](docs/adr/0001-contract.md) and
[fractional](docs/adr/0002-fractional.md) guarantees and [notice](NOTICE).
Licensed under MIT OR Apache-2.0.
