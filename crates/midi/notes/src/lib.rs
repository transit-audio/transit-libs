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

/// A validated note formatted with ASCII sharps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteName {
    class: u8,
    octave: i8,
}

impl fmt::Display for NoteName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let letter = char::from(b"CCDDEFFGGAAB"[usize::from(self.class)]);
        let suffix = if matches!(self.class, 1 | 3 | 6 | 8 | 10) { "#" } else { "" };
        write!(f, "{letter}{suffix}{}", self.octave)
    }
}

/// Create a display value, or None for numbers above 127.
pub fn note_name(note: u8, middle: MiddleC) -> Option<NoteName> {
    Some(NoteName { class: note % 12, octave: octave(note, middle)? })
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
    let mut chars = text.trim().chars();
    let natural = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let tail = chars.as_str();
    let (accidental, digits) = if let Some(rest) = tail.strip_prefix(['#', '♯']) {
        (1, rest)
    } else if let Some(rest) = tail.strip_prefix(['b', '♭']) {
        (-1, rest)
    } else {
        (0, tail)
    };
    let oct = match digits {
        "" => i64::from(bare_octave?),
        digits if digits.starts_with('-') => -i64::from(decimal(&digits[1..])?),
        digits => i64::from(decimal(digits)?),
    };
    let key = 60 + 12 * (oct - i64::from(middle.number())) + natural + accidental;
    (0..=127).contains(&key).then_some(key as u8)
}

/// Also accept unsigned ASCII decimal note numbers in 0 through 127.
pub fn parse_note_or_number(text: &str, middle: MiddleC, bare_octave: Option<i32>) -> Option<u8> {
    decimal(text.trim()).filter(|&n| n < 128).or_else(|| parse_note(text, middle, bare_octave))
}
