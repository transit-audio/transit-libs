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

## Other naming systems

Print flats, fixed-do syllables or German names by choosing them on the
display value. Read a name with the parser for that system. The system
is never guessed, because B is B natural in English and B flat in German.

~~~rust
use transit_midi_notes::{MiddleC, Naming, Spelling, note_name, parse_note_in};

let name = note_name(70, MiddleC::C4).unwrap();
assert_eq!(name.with(Naming::English, Spelling::Flats).to_string(), "Bb4");
assert_eq!(name.with(Naming::FixedDo, Spelling::Flats).to_string(), "Sib4");
assert_eq!(name.with(Naming::German, Spelling::Sharps).to_string(), "Ais4");
assert_eq!(name.with(Naming::German, Spelling::Flats).to_string(), "B4");

assert_eq!(parse_note_in("Sol#4", Naming::FixedDo, MiddleC::C4, None), Some(68));
assert_eq!(parse_note_in("Es4", Naming::German, MiddleC::C4, None), Some(63));
assert_eq!(parse_note_in("H4", Naming::German, MiddleC::C4, None), Some(71));
assert_eq!(parse_note_in("H4", Naming::English, MiddleC::C4, None), None);
~~~

See the [grammar](docs/adr/0001-contract.md), the [naming systems](docs/adr/0002-naming.md)
and the [notice](NOTICE).
Licensed under MIT OR Apache-2.0.
