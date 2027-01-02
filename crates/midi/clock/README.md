# transit-midi-clock

Estimate the period of 24 MIDI Clock pulses per quarter note from one source. Pass monotonic receipts in nanoseconds and preserve missing pulse ordinals. The caller drains pending receipts before evaluating silence. It owns transport, display smoothing and the decision to act on loss.

~~~rust
use transit_midi_clock::{Estimator, Settings};

let settings = Settings::new(12, 1_250_000, None).unwrap();
let mut clock = Estimator::new(7, settings);
clock.pulse(7, 10, 0).unwrap();
clock.pulse(7, 11, 20_000_000).unwrap();
let view = clock.snapshot();
assert_eq!(view.bpm(20_000_000), Some(125.0));
assert!(view.lost(500_000_001));
~~~

The example demonstrates arithmetic. Select settings against measured arrivals and independent timing truth. See the [contract](docs/adr/0001-contract.md).

Map device stamps and receipt times to one monotonic nanosecond timeline
before comparing them. Preserve the original event time for cadence and
the receipt time for silence. A shared unit alone does not align two
clocks. Allocate a fresh generation for each reopen, even after a device
returns. The source checks only against the current generation.

After each accepted Clock, check `source.cadence().future_stamp()`.
A stamp later than its receipt still advances the count but clears
phase and current tempo. Count the diagnostic once per Clock. The
previous period can remain held. Map timestamps causally before ingest.
Even a 1 ns lead on every other Clock prevents the two fresh admissible
Clocks needed to rebuild a fit. Repeated leads can make `lost(now)`
true while messages still arrive. A source stall indicates silence
only while a count is running.

Before Start or after Stop, polling emits no stall. Within one generation,
compare `source.cadence().serial()` across observations. A changed serial
with `future_stamp()` set means the latest Clock arrived but its timing
was rejected. The flag can persist through silence and serials can skip.
To measure silence, keep the receipt time of the last accepted Clock
in the adapter and compare it with the current time after draining input.

Query at the receipt time. Arrival here means the last accepted Clock
stamp. A query even 1 ns before that stamp returns no period, including
a held one. The second field of
`age(now)` identifies an early query. Transfer packed snapshots only
between same-version peers. A reader from before the causal guard
returns `None` for a flagged snapshot. See [causal timing](docs/adr/0003-causal.md).

For the optional trigger, `residual_ns` is a duration. The other three
fields use 65,536 units per whole. For example, 16,384 means a quarter
of the period for `fraction`, of the threshold for `growth` and of the
shorter interval for `consistency`.

Pin the same crate revision at both ends of a snapshot transfer.
The twelve cadence words have no version tag, including when embedded
in a source observation. Older readers can reject a new status bit
only when that event first occurs.
The 19 source words describe one observation. They cannot restore
the running estimator. A late cadence subscriber can read a coherent
copy of the 12 cadence words with `Snapshot::from_words`. Keep the
original producer running. See the offline consumer example.

For transport silence use monotonic receipt times, including on timestamp
rollback. Supply the old timeline's final time to `reopen`. Choose
`Loss::PulsesOnly` only when the transport lane is known intact. Otherwise
use `Loss::PossibleTransport`. A marked count may have no absolute offset.
Repeat pulse-loss reports while loss continues. Each covers only pulses
before its own ordinal.

After Stop followed by Start or Continue without intervening Clock activity, the source
waits for a fresh interval before reporting tempo. During that wait,
`source.cadence().last_admission()` still provides the historical period
and timestamp. Clock activity while stopped or a Start without a
matching Stop preserves the fit. Keep the same source and serial sequence.
For each source generation, give a Clock watermark on every control or
on none. Reopen clears the previous form. Choose again at the first
control of the new generation.
An increase over a known Stop watermark proves activity during the stop.
If Stop has no watermark, a later count can include earlier omissions
and incorrectly preserve the fit. With no watermarks, only delivered
Clocks show activity.

After a silent pause or unknown loss, the first returning Clock still
faces the interval floor against the previous arrival. A tied or short
return within the 255-interval span requires 24 clean intervals.

To follow a source, pass complete messages in receipt order. An omitted
Clock still consumes a serial. A Start received before two omissions
opens at offset two on serial three. The host decides whether to play.

~~~rust
use transit_midi_clock::{Settings, source::{Input, Source}, wire::Message};
let mut source = Source::new(1, Settings::new(12, 1_250_000, None).unwrap());
let message = Message::decode(&[0xfa]).unwrap();
source.ingest(1, 1, 0, Input::Control { message, watermark: Some(0) }).unwrap();
source.ingest(1, 2, 60_000_000, Input::Clock { serial: 3, stamp_ns: 60_000_000 }).unwrap();
assert_eq!(source.active().unwrap().offset(), Some(2));
~~~

## Place an untimed loss

Use `ingest` with the actual monotonic receipt for a timed loss. For a
loss known only by order, pass the preceding producer receipt to
`ingest_untimed_loss`. Passing the next message's stamp can silently
create a stall that depends on batching. On a new zero-based timeline
use zero before the first input. After reopening on a continuous timeline
use the reopen instant for the first anchor. These denote the same
boundary in different coordinates. The test catalog starts each new
generation at zero. If the adapter uses a different origin, translate
actual time arguments and results back into the catalog's receipt
domain before reporting them. Preserve delays and residual leads.

Every accepted input sets the floor for the next loss. A poll advances
that floor only when it emits a stall, at the stall instant. The method
returns the effective receipt and change. Only untimed losses get this
exception. A timed message before an earlier empty poll is still refused.
Drain timed messages before polling through them.

~~~rust
use transit_midi_clock::{Settings, source::{Input, Loss, Source}};
let mut s = Source::new(7, Settings::new(4, 1_250_000, None).unwrap());
s.ingest(7, 1, 10, Input::Clock { serial: 1, stamp_ns: 10 }).unwrap();
assert_eq!(s.poll(7, 20), Ok(None));
let (at, change) = s.ingest_untimed_loss(7, 2, 10, Loss::PossibleTransport).unwrap();
assert_eq!(at, 10);
assert_eq!(change.prior_stall, None);
~~~

For known omissions, number Clocks before queue admission. Capture the
running total on each control. The next Clock's gap includes omissions
already reflected by those watermarks. Never add the gap twice.

## Choose a period

Query the cadence snapshot in the Clock timestamp domain. `Held` retains
the historical admission time. It does not renew the fit or establish
phase. Before admission the caller supplies any provisional value.

Use `current_support(now)` on the same snapshot at the same instant.
Only a current period has support. Its window is full when `intervals`
equals `window`. The raw retained count can stay full after expiry.
`bridged` means the serial span exceeds the retained interval count.
A timestamp rollback or cancellation of a pending step at the serial
span limit can leave a hole even if every pulse in the retained span
arrived. Neither count proves clean timing or reveals an unusually
long spacing between consecutive serials.

~~~rust
use transit_midi_clock::{Estimator, PeriodChoice, Settings};
let mut clock = Estimator::new(7, Settings::new(4, 1_250_000, None).unwrap());
assert_eq!(clock.snapshot().period_choice(0), None);
clock.pulse(7, 1, 0).unwrap();
clock.pulse(7, 2, 20_000_000).unwrap();
let view = clock.snapshot();
let period = view.period(20_000_000).unwrap();
assert_eq!(view.period_choice(500_000_000), Some(PeriodChoice::Current(period)));
let support = view.current_support(500_000_000).unwrap();
assert_eq!((support.intervals, support.window, support.bridged), (1, 4, false));
assert_eq!(view.current_support(500_000_001), None);
assert_eq!(view.period_choice(500_000_001),
           Some(PeriodChoice::Held { period, admitted_ns: 20_000_000 }));
~~~

See [receipt ordering and period selection](docs/adr/0002-receipts.md).

## Replay a source trace

Use the [versioned text format](docs/trace.md) to record ordered receipts,
pulse stamps, controls, losses and polls. The offline example prints the
facts and snapshot after each input. See the [measurements](docs/characterization.md)
for timestamp batching, tempo changes, omitted Clocks and silence.

## Check an adapter

**An adapter with no clock source at all can pass by calculating the answers.**
Route the actual calls through one reviewed recording boundary. Record
both arguments and results, including refusals. Never substitute a model
of what the adapter should have submitted.

Run `cargo run -p transit-midi-clock --features test-support --example adapter`.
The [example](examples/adapter.rs) records arguments at the source boundary
and exercises both watermark policies. Implement `checks::Adapter` around
the same calls your consumer makes. Run `checks::check(&mut adapter)` and
require `report.passed()`. Inspect `report.result(rule)` for a failing trace.
Return `None` for unavailable observations. Keep the feature on a dev
dependency and verify the ordinary build separately. See the
[scope and limits](docs/adr/0004-adapter-checks.md).
