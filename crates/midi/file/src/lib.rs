//! Borrowed Standard MIDI Files with checked whole-file parsing and canonical writing.
//!
//! Only formats 0 and 1 with metrical division are supported. Iteration follows
//! physical order. No text decoding, interpretation of tempo conflicts or
//! conversion to wall time takes place.
#![no_std]
#![forbid(unsafe_code)]

mod read;
mod write;
pub use read::{Chunk, Chunks, Events, File, Track};
pub use write::{encoded_len, write};

/// Inclusive limits. Payload limits apply per meta or system packet.
/// Tick limits apply independently to each track.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Limits {
    pub input_bytes: usize,
    pub output_bytes: usize,
    pub chunks: usize,
    pub tracks: usize,
    pub track_bytes: usize,
    pub events: usize,
    pub payload_bytes: usize,
    pub ticks: u64,
}

impl Limits {
    /// No caller-imposed limits. Wire and address-space bounds still apply.
    pub const UNLIMITED: Self = Self {
        input_bytes: usize::MAX,
        output_bytes: usize::MAX,
        chunks: usize::MAX,
        tracks: usize::MAX,
        track_bytes: usize::MAX,
        events: usize::MAX,
        payload_bytes: usize::MAX,
        ticks: u64::MAX,
    };
}

/// Quantity that exceeded a caller-supplied bound.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Resource {
    /// Input length or proposed output end beyond the readable limit.
    InputBytes,
    /// Proposed output end or caller buffer capacity exceeded.
    OutputBytes,
    /// Count of all chunks including the header.
    Chunks,
    /// Declared track count in the header.
    Tracks,
    /// Declared or proposed body size of a single track.
    TrackBytes,
    /// Total events including explicit and synthesized ends.
    Events,
    /// Byte length of one meta or system payload.
    PayloadBytes,
    /// Absolute tick within one track.
    Ticks,
}

/// Structural failures. Sizes are in bytes. For truncated extents, available
/// counts from the start of the requested field within its enclosing extent.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Malformed {
    /// Missing initial MThd signature at byte zero.
    NotMidiFile,
    /// First unavailable file byte in a chunk header or declared body.
    Truncated { declared: u64, available: u64 },
    /// First unavailable track byte in an event, even at physical EOF.
    TrackOverrun { declared: u64, available: u64 },
    /// Header size field declares fewer than six bytes.
    ShortHeader(u32),
    /// Another MThd signature at this chunk start.
    RepeatedHeader,
    /// First surplus track header or file end before all declared tracks.
    TrackCount { declared: usize, found: usize },
    /// Header count outside 1..=65535 or other than one for format zero.
    InvalidTrackCount(usize),
    /// Invalid division field, including zero ticks or unknown time code rate.
    Division(u16),
    /// Fourth VLQ byte still has the continuation bit set.
    VlqTooLong,
    /// First VLQ byte of a multi-byte encoding below 128.
    PaddedSmallVlq,
    /// Writer delta at event start exceeds 28 bits.
    Delta(u32),
    /// Data byte where a channel status was needed.
    MissingStatus,
    /// Disallowed status at the event status position.
    Status(u8),
    /// Writer channel above 15 at the proposed status position.
    Channel(u8),
    /// Channel data byte above 127 at its byte position.
    Data(u8),
    /// Writer pitch bend above 16383 at the first data position.
    Bend(u16),
    /// Meta type byte above 127.
    MetaType(u8),
    /// First missing byte of a fixed meta prefix.
    ShortMeta { ty: u8, minimum: usize, found: usize },
    /// Sequence type after tick zero or a transmitted event.
    SequencePosition,
    /// Name type after tick zero.
    NamePosition,
    /// Channel prefix payload above 15.
    Prefix(u8),
    /// SMPTE offset type outside track zero.
    OffsetTrack,
    /// Invalid offset field at its own payload byte.
    OffsetField(u8),
    /// Key signature count byte outside -7..=7.
    Key(i8),
    /// Mode byte other than zero or one.
    Mode(u8),
    /// Track end without an end marker.
    MissingEnd,
    /// First byte after the end marker.
    AfterEnd,
    /// Intervening status while an exclusive is open.
    Interrupted { status: u8, opening: usize },
    /// Exclusive terminator before the final payload byte.
    EmbeddedTerminal,
    /// Invalid exclusive data byte at its own position.
    ExclusiveData(u8),
    /// Opening F0 of a message still open at end marker or track end.
    Unterminated { opening: usize },
    /// Writer continuation status without an open exclusive.
    UnexpectedContinuation,
    /// Writer escape status while an exclusive is open.
    EscapeDuringExclusive,
    /// Writer length field cannot represent this payload.
    PayloadLength(usize),
    /// Writer operation would exceed the four-byte track size.
    TrackLength(u64),
}

/// Recognized but unsupported encodings.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Unsupported {
    /// Format field other than zero or one.
    Format(u16),
    /// Valid SMPTE division field in a metrical-only profile.
    TimeCode(u16),
}

/// Additional restrictions of this reader and writer.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Profile {
    /// Zero microseconds per quarter at the start of the tempo payload.
    ZeroTempo,
}

/// Stable classification and failure details.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Reason {
    /// Wire grammar or writer value violation.
    Malformed(Malformed),
    /// Encoding outside the supported subset.
    Unsupported(Unsupported),
    /// Additional file contract violation.
    Profile(Profile),
    /// Limit at the checked field or operation start, or first unavailable output byte for a short buffer.
    Resource { resource: Resource, required: u64, ceiling: u64 },
}

/// Absolute byte location and zero-based source ordinals where known.
/// Writer locations refer to the proposed canonical output.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Error {
    pub offset: usize,
    pub chunk: Option<usize>,
    pub track: Option<usize>,
    pub event: Option<usize>,
    /// Last reached track tick before admission or a valid delta, then the event tick.
    pub tick: Option<u64>,
    pub reason: Reason,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{:?} at byte {}", self.reason, self.offset)?;
        if let Some(track) = self.track {
            write!(f, ", track {track}")?;
        }
        if let Some(event) = self.event {
            write!(f, ", event {event}")?;
        }
        if let Some(tick) = self.tick {
            write!(f, ", tick {tick}")?;
        }
        Ok(())
    }
}
impl core::error::Error for Error {}

#[derive(Default, Clone, Copy)]
struct Place {
    chunk: Option<usize>,
    track: Option<usize>,
    event: Option<usize>,
    tick: Option<u64>,
}
impl Place {
    fn error(self, offset: usize, reason: Reason) -> Error {
        Error { offset, chunk: self.chunk, track: self.track, event: self.event, tick: self.tick, reason }
    }
    fn bad(self, offset: usize, why: Malformed) -> Error {
        self.error(offset, Reason::Malformed(why))
    }
    fn check(self, at: usize, resource: Resource, required: u64, ceiling: u64) -> Result<(), Error> {
        if required > ceiling { Err(self.error(at, Reason::Resource { resource, required, ceiling })) } else { Ok(()) }
    }
}

fn header(format: u16, count: usize, division: u16, limits: Limits) -> Result<(), Error> {
    let p = Place { chunk: Some(0), ..Place::default() };
    if format > 1 {
        return Err(p.error(8, Reason::Unsupported(Unsupported::Format(format))));
    }
    if !(1..=65535).contains(&count) || (format == 0 && count != 1) {
        return Err(p.bad(10, Malformed::InvalidTrackCount(count)));
    }
    p.check(10, Resource::Tracks, count as u64, limits.tracks as u64)?;
    if division == 0 || division >= 32768 {
        let [rate, ticks] = division.to_be_bytes();
        if matches!(rate as i8, -24 | -25 | -29 | -30) && ticks != 0 {
            return Err(p.error(12, Reason::Unsupported(Unsupported::TimeCode(division))));
        }
        return Err(p.bad(12, Malformed::Division(division)));
    }
    Ok(())
}

/// Unsigned MIDI data values, including the original note-on velocity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    NoteOff { key: u8, velocity: u8 },
    NoteOn { key: u8, velocity: u8 },
    PolyPressure { key: u8, pressure: u8 },
    ControlChange { controller: u8, value: u8 },
    ProgramChange(u8),
    ChannelPressure(u8),
    PitchBend(u16),
}

/// Individual packets. An escape outside an exclusive message is opaque.
/// The writer validates all fields, including the distinction between escape
/// and continuation, before modifying output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind<'a> {
    Channel { channel: u8, message: Message },
    Meta { ty: u8, payload: &'a [u8] },
    Start(&'a [u8]),
    Continue(&'a [u8]),
    Escape(&'a [u8]),
}

/// Ordered input to the writer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event<'a> {
    pub delta: u32,
    pub kind: Kind<'a>,
}

/// Event in the original file. Offset points at the delta. Nonminimal
/// indicates padding on either the delta or payload length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocatedEvent<'a> {
    pub track: usize,
    pub ordinal: usize,
    pub offset: usize,
    pub delta: u32,
    pub tick: u64,
    pub kind: Kind<'a>,
    pub nonminimal: bool,
}

/// Recognized meta fields. Rate is the raw two-bit code from the hour byte.
/// Unknown payloads and text are uninterpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meta<'a> {
    Sequence(u16),
    Text(&'a [u8]),
    Copyright(&'a [u8]),
    Name(&'a [u8]),
    Instrument(&'a [u8]),
    Lyric(&'a [u8]),
    Marker(&'a [u8]),
    Cue(&'a [u8]),
    Prefix(u8),
    End,
    Tempo(u32),
    Offset { rate: u8, hour: u8, minute: u8, second: u8, frame: u8, fraction: u8 },
    TimeSignature { numerator: u8, denominator_exponent: u8, clocks: u8, thirty_seconds: u8 },
    Key { sharps: i8, minor: bool },
    Unknown { ty: u8, payload: &'a [u8] },
}

fn minimum(ty: u8) -> usize {
    match ty {
        0 | 0x59 => 2,
        0x20 => 1,
        0x51 => 3,
        0x54 => 5,
        0x58 => 4,
        _ => 0,
    }
}
impl<'a> Kind<'a> {
    /// Decode a meta event and separate any fixed-field extension.
    /// Returns None for other events or insufficient bytes. For manually
    /// constructed events this accessor does not check semantic validity.
    pub fn meta(self) -> Option<(Meta<'a>, &'a [u8])> {
        let Self::Meta { ty, payload: b } = self else {
            return None;
        };
        let n = minimum(ty);
        let extra = b.get(n..)?;
        use Meta::*;
        let value = match ty {
            0 => Sequence(u16::from_be_bytes([b[0], b[1]])),
            1 => Text(b),
            2 => Copyright(b),
            3 => Name(b),
            4 => Instrument(b),
            5 => Lyric(b),
            6 => Marker(b),
            7 => Cue(b),
            0x20 => Prefix(b[0]),
            0x2f => End,
            0x51 => Tempo(u32::from_be_bytes([0, b[0], b[1], b[2]])),
            0x54 => Offset { rate: (b[0] >> 5) & 3, hour: b[0] & 31, minute: b[1], second: b[2], frame: b[3], fraction: b[4] },
            0x58 => TimeSignature { numerator: b[0], denominator_exponent: b[1], clocks: b[2], thirty_seconds: b[3] },
            0x59 => Key { sharps: b[0] as i8, minor: b[1] != 0 },
            _ => Unknown { ty, payload: b },
        };
        Some((value, if n > 0 || ty == 0x2f { extra } else { &b[b.len()..] }))
    }
}

const MAX: u32 = 0x0fff_ffff;
#[derive(Default, Clone, Copy)]
struct State {
    tick: u64,
    running: Option<u8>,
    opening: Option<(usize, Place)>,
    transmitted: bool,
    ended: bool,
}
impl State {
    fn advance(&mut self, p: &mut Place, at: usize, delta: u32, limits: Limits) -> Result<(), Error> {
        if delta > MAX {
            return Err(p.bad(at, Malformed::Delta(delta)));
        }
        // A track's checked u32 byte extent bounds the accumulated tick.
        self.tick += u64::from(delta);
        p.tick = Some(self.tick);
        p.check(at, Resource::Ticks, self.tick, limits.ticks)
    }

    fn status(&mut self, p: Place, at: usize, status: u8) -> Result<(), Error> {
        if let Some((opening, _)) = self.opening
            && matches!(status, 0x80..=0xf0)
        {
            return Err(p.bad(at, Malformed::Interrupted { status, opening }));
        }
        self.running = (status < 0xf0).then_some(status);
        if status != 0xff {
            self.transmitted = true;
        }
        if status == 0xf0 {
            self.opening = Some((at, p));
        }
        Ok(())
    }
    fn packet(&mut self, p: Place, at: usize, b: &[u8]) -> Result<(), Error> {
        if self.opening.is_some() {
            for (i, &v) in b.iter().enumerate() {
                if v == 0xf7 {
                    if i + 1 != b.len() {
                        return Err(p.bad(at + i, Malformed::EmbeddedTerminal));
                    }
                    self.opening = None;
                } else if v > 127 {
                    return Err(p.bad(at + i, Malformed::ExclusiveData(v)));
                }
            }
        }
        Ok(())
    }
    fn require_closed(&self) -> Result<(), Error> {
        if let Some((opening, place)) = self.opening {
            return Err(place.bad(opening, Malformed::Unterminated { opening }));
        }
        Ok(())
    }
    fn meta_type(&self, p: Place, at: usize, ty: u8) -> Result<(), Error> {
        use Malformed::*;
        let why = match ty {
            128.. => MetaType(ty),
            0 if self.tick != 0 || self.transmitted => SequencePosition,
            3 if self.tick != 0 => NamePosition,
            0x54 if p.track != Some(0) => OffsetTrack,
            0x2f => return self.require_closed(),
            _ => return Ok(()),
        };
        Err(p.bad(at, why))
    }
    fn fields(&mut self, p: Place, at: usize, ty: u8, b: &[u8]) -> Result<(), Error> {
        use Malformed::*;
        let n = minimum(ty);
        if b.len() < n {
            return Err(p.bad(at + b.len(), ShortMeta { ty, minimum: n, found: b.len() }));
        }
        match ty {
            0x20 if b[0] > 15 => return Err(p.bad(at, Prefix(b[0]))),
            0x2f => self.ended = true,
            0x51 if b[..3] == [0; 3] => {
                return Err(p.error(at, Reason::Profile(Profile::ZeroTempo)));
            }
            0x54 => {
                let rate = [24, 25, 30, 30][usize::from((b[0] >> 5) & 3)];
                for (i, max) in [23, 59, 59, rate - 1, 99].into_iter().enumerate() {
                    if (if i == 0 { b[i] & 0x9f } else { b[i] }) > max {
                        return Err(p.bad(at + i, OffsetField(b[i])));
                    }
                }
            }
            0x59 if !(-7..=7).contains(&(b[0] as i8)) => return Err(p.bad(at, Key(b[0] as i8))),
            0x59 if b[1] > 1 => return Err(p.bad(at + 1, Mode(b[1]))),
            _ => {}
        }
        Ok(())
    }
}
