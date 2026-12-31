//! Complete MIDI 1 transport messages. Frame interleaved bytes upstream.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SongPosition(u16);

impl SongPosition {
    pub const fn new(value: u16) -> Option<Self> {
        if value < 16384 { Some(Self(value)) } else { None }
    }
    pub const fn value(self) -> u16 {
        self.0
    }
    pub const fn pulses(self) -> u32 {
        self.0 as u32 * 6
    }
    pub const fn ticks(self) -> u32 {
        self.0 as u32 * 240
    }
    pub fn from_pulses(value: u32) -> Option<Self> {
        if !value.is_multiple_of(6) {
            return None;
        }
        Self::new(u16::try_from(value / 6).ok()?)
    }
    pub fn from_ticks(value: u32) -> Option<Self> {
        if !value.is_multiple_of(240) {
            return None;
        }
        Self::new(u16::try_from(value / 240).ok()?)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    Clock,
    Start,
    Continue,
    Stop,
    Position(SongPosition),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    Empty,
    DataAsStatus,
    Length,
    InvalidData(usize),
    Unrelated(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoded([u8; 3]);
impl Encoded {
    pub fn bytes(&self) -> &[u8] {
        if self.0[0] == 0xf2 { &self.0 } else { &self.0[..1] }
    }
}

impl Message {
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        let Some(&status) = bytes.first() else { return Err(DecodeError::Empty) };
        let message = match status {
            0..=127 => return Err(DecodeError::DataAsStatus),
            0xf8 => Self::Clock,
            0xfa => Self::Start,
            0xfb => Self::Continue,
            0xfc => Self::Stop,
            0xf2 => {
                let [_, lo, hi] = *bytes else { return Err(DecodeError::Length) };
                if lo >= 128 {
                    return Err(DecodeError::InvalidData(1));
                }
                if hi >= 128 {
                    return Err(DecodeError::InvalidData(2));
                }
                return Ok(Self::Position(SongPosition(u16::from(lo) | (u16::from(hi) << 7))));
            }
            _ => return Err(DecodeError::Unrelated(status)),
        };
        if bytes.len() == 1 { Ok(message) } else { Err(DecodeError::Length) }
    }
    pub fn encode(self) -> Encoded {
        let status = match self {
            Self::Clock => 0xf8,
            Self::Start => 0xfa,
            Self::Continue => 0xfb,
            Self::Stop => 0xfc,
            Self::Position(p) => return Encoded([0xf2, (p.0 & 127) as u8, (p.0 >> 7) as u8]),
        };
        Encoded([status, 0, 0])
    }
}
