# transit-midi-file

Read and write Standard MIDI files in memory without allocation. Validate the
whole input once, then borrow tracks and events. Supply your own limits and
destination storage. There is no dependency on a transport or tempo map.

[Diagnostic rules and byte locations](docs/adr/0002-diagnostics.md)
describe the closed error enums. Match the variants for program logic.
Supported targets have 32-bit or 64-bit pointers. The writer takes immutable
event slices or a complete validated file. Supply slices to export a subset.

~~~rust
use transit_midi_file::{encoded_len, write, Event, File, Kind, Limits, Message};

let limits = Limits { input_bytes: 1024, output_bytes: 1024, events: 16,
                      tracks: 1, ..Limits::UNLIMITED };
let events = [Event {
    delta: 96,
    kind: Kind::Channel { channel: 2, message: Message::ProgramChange(10) },
}];
let tracks = [&events[..]];
let size = encoded_len(0, 96, &tracks, limits).unwrap();
let mut buffer = [0u8; 64];
let written = write(0, 96, &tracks, limits, &mut buffer).unwrap();
assert_eq!(size, written);
let file = File::parse(&buffer[..written], limits).unwrap();
assert_eq!(file.event_count(), 2); // Includes the synthesized end.
let track = file.tracks().next().unwrap();
assert_eq!(track.events().next().unwrap().tick, 96);
~~~

Use formats 0 and 1 with ticks per quarter. Format 2 and SMPTE division are
unsupported. Track names belong at tick zero. Missing end markers on input,
mismatched counts and malformed track payloads are errors. A writer accepts
an omitted terminal marker and appends one at the last tick. Canonical output
preserves event order and payloads but can change file bytes. Read the
[file contract](docs/adr/0001-contract.md) before migrating byte comparisons.

## Verification

The library and synthetic corpus were independently authored from one profile
in separate directories. Instruction-based isolation was checked against the
recorded commands. No existing parser, third-party MIDI files or recordings
were inputs. The [tests](tests/pins.rs) adapt the public API to an
[independent corpus](tests/oracle/mod.rs). Run `cargo test -p transit-midi-file`
to regenerate the cases in memory, including 32,768 seeded hostile inputs and
million-event read and write checks.

The [import and export replay](tests/boundary.rs) compares absolute ticks,
track order and message data before and after canonical writing. Events at
the same tick retain their order within each track. The file supplies no
playback priority between tracks. The synthetic replay was authored from
the public contract and API in a separate directory. Its command record
was checked for access to other inputs.
