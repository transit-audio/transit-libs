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

See the [contract](docs/adr/0001-contract.md) and [notice](NOTICE).
Licensed under MIT OR Apache-2.0.
