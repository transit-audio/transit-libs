# transit-midi-notes

Format and parse seven-bit MIDI notes without allocation or dependencies.
Choose the name of note 60 explicitly. Use the number-enabled parser for
fields that also accept a decimal note number.

~~~rust
use transit_midi_notes::{MiddleC, note_name, parse_note, parse_note_or_number};

assert_eq!(note_name(61, MiddleC::C4).unwrap().to_string(), "C#4");
assert_eq!(parse_note("D♭4", MiddleC::C4, None), Some(61));
assert_eq!(parse_note("F#", MiddleC::C3, Some(3)), Some(66));
assert_eq!(parse_note_or_number("60", MiddleC::C3, None), Some(60));
~~~

See the [grammar](docs/adr/0001-contract.md) and [notice](NOTICE).
Licensed under MIT OR Apache-2.0.
