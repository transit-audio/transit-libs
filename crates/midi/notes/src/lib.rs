//! MIDI note text with an explicit middle C convention.
//!
//! ```
//! use transit_midi_notes::{MiddleC, note_name, octave, parse_note, parse_note_or_number};
//! let convention = MiddleC::C4;
//! assert_eq!(octave(60, convention), Some(4));
//! assert_eq!(note_name(60, convention).unwrap().to_string(), "C4");
//! assert_eq!(parse_note("B#3", convention, None), Some(60));
//! assert_eq!(parse_note_or_number("60", convention, None), Some(60));
//! ```
//!
//! Other [naming systems](Naming) are opt-in. A name is read only in the
//! system the caller selects, because B means different notes in English
//! and German.
//!
//! ```
//! use transit_midi_notes::{MiddleC, Naming, Spelling, note_name, parse_note_in};
//! let c4 = MiddleC::C4;
//! let name = note_name(70, c4).unwrap();
//! assert_eq!(name.with(Naming::English, Spelling::Flats).to_string(), "Bb4");
//! assert_eq!(name.with(Naming::FixedDo, Spelling::Flats).to_string(), "Sib4");
//! assert_eq!(name.with(Naming::German, Spelling::Flats).to_string(), "B4");
//! assert_eq!(parse_note_in("Sol#4", Naming::FixedDo, c4, None), Some(68));
//! assert_eq!(parse_note_in("B4", Naming::German, c4, None), Some(70));
//! assert_eq!(parse_note_in("B4", Naming::English, c4, None), Some(71));
//! ```
#![no_std]
#![forbid(unsafe_code)]

use core::fmt;

/// The spelling of MIDI note 60.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiddleC {
    /// Note 0 is C-2.
    C3,
    /// Note 0 is C-1.
    C4,
}

impl MiddleC {
    fn number(self) -> i8 {
        match self {
            Self::C3 => 3,
            Self::C4 => 4,
        }
    }
}

/// Octave of a seven-bit note, or None for numbers above 127.
pub fn octave(note: u8, middle: MiddleC) -> Option<i8> {
    (note < 128).then_some((note / 12) as i8 - 5 + middle.number())
}

/// The vocabulary for the twelve pitch classes. Octaves stay decimal.
/// More systems may be added, so a `match` needs a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Naming {
    /// Letters C D E F G A B with # or b.
    English,
    /// Syllables Do Re Mi Fa Sol La Si with # or b. Do is always C.
    FixedDo,
    /// Letters C D E F G A H with the suffixes is and es. B is B flat,
    /// Es is E flat and As is A flat.
    German,
}

/// How to write the five notes between the naturals.
/// More spellings may be added, so a `match` needs a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Spelling {
    /// Raise the note below, as in C# or Cis.
    Sharps,
    /// Lower the note above, as in Db or Des.
    Flats,
}

const NAMES: [[[&str; 12]; 2]; 3] = [
    [["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"], ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"]],
    [
        ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"],
        ["Do", "Reb", "Re", "Mib", "Mi", "Fa", "Solb", "Sol", "Lab", "La", "Sib", "Si"],
    ],
    [["C", "Cis", "D", "Dis", "E", "F", "Fis", "G", "Gis", "A", "Ais", "H"], ["C", "Des", "D", "Es", "E", "F", "Ges", "G", "As", "A", "B", "H"]],
];

/// A validated note. The default format is English with ASCII sharps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteName {
    class: u8,
    octave: i8,
    naming: Naming,
    spelling: Spelling,
}

impl NoteName {
    /// Select the vocabulary and accidental direction used by Display.
    /// Every result reads back as the same note through [`parse_note_in`]
    /// with the same naming and middle C.
    #[must_use]
    pub fn with(self, naming: Naming, spelling: Spelling) -> Self {
        Self { naming, spelling, ..self }
    }
}

impl fmt::Display for NoteName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = NAMES[self.naming as usize][self.spelling as usize][usize::from(self.class)];
        write!(f, "{name}{}", self.octave)
    }
}

/// Create a display value, or None for numbers above 127.
pub fn note_name(note: u8, middle: MiddleC) -> Option<NoteName> {
    Some(NoteName { class: note % 12, octave: octave(note, middle)?, naming: Naming::English, spelling: Spelling::Sharps })
}

fn decimal(text: &str) -> Option<u8> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Read a letter A–G in either case and an optional sharp (# or ♯) or flat
/// (b or ♭). A missing octave requires a default. Decimal octaves allow
/// a minus sign and leading zeros. Ignore surrounding whitespace.
/// Return None for malformed names or results outside 0 through 127.
pub fn parse_note(text: &str, middle: MiddleC, bare_octave: Option<i32>) -> Option<u8> {
    parse_note_in(text, Naming::English, middle, bare_octave)
}

// Remove an ASCII prefix in either case. Other characters must match exactly.
fn strip<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

fn sign(tail: &str) -> (i64, &str) {
    if let Some(rest) = tail.strip_prefix(['#', '♯']) {
        (1, rest)
    } else if let Some(rest) = tail.strip_prefix(['b', '♭']) {
        (-1, rest)
    } else {
        (0, tail)
    }
}

// Semitones above C for the named letter's own octave, then the octave text.
fn pitch(text: &str, naming: Naming) -> Option<(i64, &str)> {
    if naming == Naming::FixedDo {
        const SYLLABLES: [(&str, i64); 9] = [("sol", 7), ("do", 0), ("re", 2), ("ré", 2), ("rÉ", 2), ("mi", 4), ("fa", 5), ("la", 9), ("si", 11)];
        let (natural, tail) = SYLLABLES.iter().find_map(|&(name, n)| Some((n, strip(text, name)?)))?;
        let (accidental, digits) = sign(tail);
        return Some((natural + accidental, digits));
    }
    let mut chars = text.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let tail = chars.as_str();
    let natural = match (letter, naming) {
        ('C', _) => 0,
        ('D', _) => 2,
        ('E', _) => 4,
        ('F', _) => 5,
        ('G', _) => 7,
        ('A', _) => 9,
        ('B', Naming::English) | ('H', Naming::German) => 11,
        // German B is already lowered and takes no suffix.
        ('B', Naming::German) => return Some((10, tail)),
        _ => return None,
    };
    if naming == Naming::English {
        let (accidental, digits) = sign(tail);
        return Some((natural + accidental, digits));
    }
    if let Some(digits) = strip(tail, "is") {
        return Some((natural + 1, digits));
    }
    // E and A contract to Es and As. H lowers only as B.
    let flat = match letter {
        'E' | 'A' => strip(tail, "s"),
        'H' => None,
        _ => strip(tail, "es"),
    };
    Some(flat.map_or((natural, tail), |digits| (natural - 1, digits)))
}

/// Read a name in one naming system. [`Naming::English`] is [`parse_note`].
///
/// [`Naming::FixedDo`] reads a syllable in either ASCII case, with é or É
/// also accepted in Re, then the same optional sharp or flat as English.
/// [`Naming::German`] reads a letter in either case and an optional is or
/// es suffix in either case. It accepts Es, As and B for the lowered E, A
/// and H, and rejects #, ♯, b, ♭, Hes, Bes and Bis. Octave, default,
/// whitespace and range rules are the same in every system.
pub fn parse_note_in(text: &str, naming: Naming, middle: MiddleC, bare_octave: Option<i32>) -> Option<u8> {
    let (class, digits) = pitch(text.trim(), naming)?;
    let oct = match digits {
        "" => i64::from(bare_octave?),
        digits if digits.starts_with('-') => -i64::from(decimal(&digits[1..])?),
        digits => i64::from(decimal(digits)?),
    };
    let key = 60 + 12 * (oct - i64::from(middle.number())) + class;
    (0..=127).contains(&key).then_some(key as u8)
}

/// Also accept unsigned ASCII decimal note numbers in 0 through 127.
pub fn parse_note_or_number(text: &str, middle: MiddleC, bare_octave: Option<i32>) -> Option<u8> {
    parse_note_or_number_in(text, Naming::English, middle, bare_octave)
}

/// [`parse_note_in`] that also accepts unsigned ASCII decimal note numbers
/// in 0 through 127.
pub fn parse_note_or_number_in(text: &str, naming: Naming, middle: MiddleC, bare_octave: Option<i32>) -> Option<u8> {
    decimal(text.trim()).filter(|&n| n < 128).or_else(|| parse_note_in(text, naming, middle, bare_octave))
}
