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
use transit_time_musical::{Limit::AtMost, Limits, Stop};
let limits = Limits { bytes: AtMost(4096), visits: AtMost(100) };
let map = PreparedMap::prepare(48_000, &changes, limits, Stop::Never).result.unwrap();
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

For sample-anchored events, keep the original sample and the map
revision alongside the result of `sample_threshold`. Compare its code
directly with the rendered tick code. Use `frame_at_code` for whole
frame projections on that same grid. See [grid thresholds](docs/adr/0007-grid-thresholds.md).

For signed bars and beats, move the prepared tempo map into a
`meter::Grid` off the audio thread. Tick zero starts bar 1. At tick −1
in 4/4 the coordinate is bar 0, beat 4, tick 959. Preserve authored ticks
when multiple ticks can land on one frame.

Use `containing` for the bar that has begun and `nearest` for the
coordinate closest to a frame. For example, at 44,101 Hz and 180 BPM,
a new 1/4 bar at tick 960 rounds to frame 14,700 but starts at 14,701.
Use `changes` to seed both source indices and enumerate later changes
inside a continuous block. Restart after a locate, loop or revision
switch. See the [meter decision](docs/adr/0005-meter.md).

| Need | Operation | Cost |
| --- | --- | --- |
| Event placement | `fractional_frame`, `frame_at_pulse` or `fractional_tick`, then `nearest` | One search, no allocation |
| Fractional view | `as_f64`, tick `as_pulses`, or `end.difference(start)` | Fixed integer work |
| Continue playback across revisions | `old.reanchor(&new, base, remainder)` | Two pinned maps, no allocation |
| Place one stored frame exactly | `old.place_in(&new, frame, limits, stop)` | Off-thread, may allocate |
| Move many stored frames | `Retime::prepare(&old, &new, limits, stop)`, then `place` | Prepare and drop off-thread, no per-position allocation |

~~~rust
use transit_time_musical::{Change, Frame, PreparedMap, Retime, Tempo, Tick};
use transit_time_musical::{Limit::AtMost, Limits, Stop};
let limits = Limits { bytes: AtMost(4096), visits: AtMost(100) };
let map = |b| PreparedMap::prepare(
    48_000, &[Change { tick: Tick(0), tempo: Tempo::Binary64(b) }], limits, Stop::Never
).result.unwrap();
let old = map(135.0);
let new = map(120.0);
let end = old.frame_at_pulse(9.0 / 128.0).unwrap();
assert_eq!(end.as_f64(), 62.5);
assert_eq!(end.nearest(), Frame(63));
assert_eq!(old.reanchor(&new, Frame(62), 0.5).unwrap().as_f64(), 70.3125);
let edit = Retime::prepare(&old, &new, limits, Stop::Never).result.unwrap();
assert_eq!(edit.place(Frame(60)).unwrap(), Frame(68));
~~~

Use the same sample rate across revisions. Keep integer and fractional
parts separate on live ingress. Never round a view to decide eligibility
or final placement. A live estimate has no exact placement method.
For follower comparisons use the same pulse value for wrap and span.

## Off-thread cost

Choose a byte ceiling and a visit ceiling independently with `AtMost`
or `Unlimited`. Neither has a default. Pass `Stop::Never` or
`Stop::Poll(&mut should_cancel)`. All limits apply to one call.
Retire old tables off-thread. Keep the previous revision on failure.

~~~rust
use transit_time_musical::{Change, Estimate, Limit::AtMost, Limits, PreparedMap, Stop, Tempo, Tick};
let events = [Change { tick: Tick(0), tempo: Tempo::Micros(500_000) }];
let mut should_cancel = || false;
let limits = Limits { bytes: AtMost(4096), visits: AtMost(100) };
let preflight = Estimate::map(&events, limits, Stop::Poll(&mut should_cancel));
assert_eq!(preflight.result.unwrap().scratch, 0);
let report = PreparedMap::prepare(48_000, &events, limits, Stop::Poll(&mut should_cancel));
assert_eq!(report.usage.retained_bytes, report.usage.peak_bytes);
assert!(report.result.is_ok());
~~~

Map preflight is optional. It polls before each source tag and charges
up to one visit per start. The estimate describes possible reservations,
even if the supplied byte allowance would refuse them. The scan allocates
nothing. Placement and retime estimates use only the two start counts
and take constant time. Preparation never runs preflight implicitly.

A visit is a processed row or scanned wide digit. Searches, fixed work
and polls are excluded. Zero visits can still permit a fast placement.
Bytes cover requested heap payload, excluding inputs, pinned maps,
allocator overhead and stack. A poll can wait for an entire limb scan
or allocation. Cancellation has no promised deadline.

Read `report.usage` on success and failure. A denied scan or reservation
is excluded. Completed work and peak bytes remain charged. Failure
retains zero bytes. Handle ByteLimit, WorkLimit and Cancelled separately
from Map(Storage), rate mismatch and invalid input. See the runnable
[sequence meter](examples/sequence.rs) for overlapping lifetimes and retry.

### Migration

Replace `prepare_extended` and `prepare_with` with `prepare` and
`place_in_with` with `place_in`. Replace the mutable Resources argument
with Limits by value and a Stop choice. Handle `report.result` instead
of assuming a bare Result. See the [policy](docs/adr/0004-policy.md).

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
