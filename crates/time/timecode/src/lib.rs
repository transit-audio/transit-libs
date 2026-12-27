//! Exact conversions between signed sample positions, video frames and elapsed labels.
//!
//! Frame zero starts at sample zero. A boundary between samples belongs to the
//! new frame starting with the first sample on or after that boundary.
//!
//! ```
//! use transit_time_timecode::{Error, Rate};
//!
//! let rate = Rate::Fps29_97;
//! assert_eq!(rate.ratio(), (30_000, 1_001));
//! assert_eq!(rate.first_sample(2, 48_000), Ok(3_204));
//! assert_eq!(rate.frame_at(3_203, 48_000), Ok(1));
//! assert_eq!(rate.frame_at(3_204, 48_000), Ok(2));
//! assert_eq!(rate.frame_at(-1, 48_000), Ok(-1));
//! assert_eq!(rate.frame_at(0, 0), Err(Error::InvalidSampleRate));
//! ```
//!
//! Drop-frame numbering skips labels while keeping the same physical cadence.
//! The sign applies to the entire label, and hours continue past midnight.
//!
//! ```
//! use transit_time_timecode::{Error, Label, Rate};
//!
//! let rate = Rate::Fps29_97Drop;
//! let label = Label { negative: true, hours: 0, minutes: 1, seconds: 0, frames: 2 };
//! assert_eq!(rate.label(-1_800), label);
//! assert_eq!(rate.frame_number(label), Ok(-1_800));
//! assert_eq!(rate.frame_number(Label { frames: 1, ..label }), Err(Error::SkippedLabel));
//! assert_eq!(rate.label(24 * 107_892).hours, 24);
//! ```

#![no_std]
#![forbid(unsafe_code)]

/// Frame cadence and label numbering. Fractional names abbreviate exact ratios.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rate {
    /// 24000/1001 frames per second.
    Fps23_976,
    /// 24 frames per second.
    Fps24,
    /// 25 frames per second.
    Fps25,
    /// 30000/1001 frames per second.
    Fps29_97,
    /// 30000/1001 frames per second with drop-frame numbering.
    Fps29_97Drop,
    /// 30 frames per second.
    Fps30,
    /// 48000/1001 frames per second.
    Fps47_952,
    /// 48 frames per second.
    Fps48,
    /// 50 frames per second.
    Fps50,
    /// 60000/1001 frames per second.
    Fps59_94,
    /// 60000/1001 frames per second with drop-frame numbering.
    Fps59_94Drop,
    /// 60 frames per second.
    Fps60,
    /// 100 frames per second.
    Fps100,
    /// 120000/1001 frames per second.
    Fps119_88,
    /// 120 frames per second.
    Fps120,
}

/// Elapsed timecode fields, validated by [`Rate::frame_number`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Label {
    /// True for positions before frame zero. Either sign is accepted at zero.
    pub negative: bool,
    /// Whole hours without daily rollover.
    pub hours: u64,
    /// Minute within the hour, from 0 through 59.
    pub minutes: u8,
    /// Second within the minute, from 0 through 59.
    pub seconds: u8,
    /// Zero-based frame field within the nominal second, subject to skipped labels.
    pub frames: u8,
}

/// A failed sample or label conversion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// Sample rate outside 8,000 through 768,000 Hz inclusive.
    InvalidSampleRate,
    /// Minute, second or frame field outside its nominal range.
    InvalidField,
    /// Label omitted by drop-frame numbering.
    SkippedLabel,
    /// The signed result cannot fit in an [`i64`].
    Overflow,
}

fn narrow(value: i128) -> Result<i64, Error> {
    i64::try_from(value).map_err(|_| Error::Overflow)
}

// Divide first so only the integral part needs widening. The Euclidean
// remainder is nonnegative even at i64::MIN. Its scaled value plus the
// ceiling bias is below 2^47 for every supported rate (ADR 0002).
fn scale(position: i64, factor: i64, divisor: i64, bias: i64) -> Result<i64, Error> {
    let whole = position.div_euclid(divisor);
    let remainder = position.rem_euclid(divisor);
    let fraction = (remainder * factor + bias) / divisor;
    narrow(i128::from(whole) * i128::from(factor) + i128::from(fraction))
}

impl Rate {
    /// Exact reduced frames per second as (numerator, denominator).
    pub fn ratio(self) -> (u32, u32) {
        match self {
            Self::Fps23_976 => (24_000, 1_001),
            Self::Fps24 => (24, 1),
            Self::Fps25 => (25, 1),
            Self::Fps29_97 | Self::Fps29_97Drop => (30_000, 1_001),
            Self::Fps30 => (30, 1),
            Self::Fps47_952 => (48_000, 1_001),
            Self::Fps48 => (48, 1),
            Self::Fps50 => (50, 1),
            Self::Fps59_94 | Self::Fps59_94Drop => (60_000, 1_001),
            Self::Fps60 => (60, 1),
            Self::Fps100 => (100, 1),
            Self::Fps119_88 => (120_000, 1_001),
            Self::Fps120 => (120, 1),
        }
    }

    // Frames per sample. Both factors are positive and below 2^30, so
    // multiplying either by any signed 64-bit position is exact in i128.
    fn per_sample(self, hz: u32) -> Result<(i64, i64), Error> {
        if !(8_000..=768_000).contains(&hz) {
            return Err(Error::InvalidSampleRate);
        }
        let (n, d) = self.ratio();
        Ok((i64::from(n), i64::from(hz) * i64::from(d)))
    }

    /// Frame containing this sample, rounding toward negative infinity.
    /// Returns [`Error::InvalidSampleRate`] outside 8,000 through 768,000 Hz.
    pub fn frame_at(self, sample: i64, hz: u32) -> Result<i64, Error> {
        let (n, d) = self.per_sample(hz)?;
        scale(sample, n, d, 0)
    }

    /// First sample in this frame, rounding toward positive infinity.
    /// Returns [`Error::InvalidSampleRate`] outside 8,000 through 768,000 Hz
    /// or [`Error::Overflow`] if the boundary lies outside the sample range
    /// after rounding.
    pub fn first_sample(self, frame: i64, hz: u32) -> Result<i64, Error> {
        let (n, d) = self.per_sample(hz)?;
        scale(frame, d, n, n - 1)
    }

    fn numbering(self) -> (i128, i128) {
        let (n, d) = self.ratio();
        let base = if d == 1 { n } else { n / 1_000 };
        let skipped = match self {
            Self::Fps29_97Drop => 2,
            Self::Fps59_94Drop => 4,
            _ => 0,
        };
        (i128::from(base), skipped)
    }

    /// Label any signed frame, including [`i64::MIN`]. Zero has positive sign.
    pub fn label(self, frame: i64) -> Label {
        let (base, skipped) = self.numbering();
        let count = i128::from(frame).abs();
        let full = 60 * base;
        let short = full - skipped;
        let block = full + 9 * short;
        let within = count % block;

        // Each ten-minute block starts with one full minute. Each following
        // minute starts at frame field 'skipped' in its first second.
        let (minute, offset) = if within < full {
            (0, within)
        } else {
            let tail = within - full;
            (1 + tail / short, skipped + tail % short)
        };
        let minutes = 10 * (count / block) + minute;
        // Even the shortest hour spans 86,400 frames. The remaining
        // fields are bounded by 59, 59 and base - 1 (at most 119).
        Label {
            negative: frame < 0,
            hours: (minutes / 60) as u64,
            minutes: (minutes % 60) as u8,
            seconds: (offset / base) as u8,
            frames: (offset % base) as u8,
        }
    }

    /// Convert an elapsed label to a signed frame number.
    ///
    /// Checks field ranges before skipped labels and finally overflow.
    /// At second zero of minutes other than multiples of ten, drop rates
    /// omit the first two (29.97) or four (59.94) frame fields.
    pub fn frame_number(self, label: Label) -> Result<i64, Error> {
        let (base, skipped) = self.numbering();
        let field = i128::from(label.frames);
        if label.minutes >= 60 || label.seconds >= 60 || field >= base {
            return Err(Error::InvalidField);
        }
        if !label.minutes.is_multiple_of(10) && label.seconds == 0 && field < skipped {
            return Err(Error::SkippedLabel);
        }

        // Even u64::MAX hours at 120 fps requires fewer than 84 bits.
        let minutes = i128::from(label.hours) * 60 + i128::from(label.minutes);
        let seconds = minutes * 60 + i128::from(label.seconds);
        let omissions = (minutes - minutes / 10) * skipped;
        let count = seconds * base + field - omissions;
        narrow(if label.negative { -count } else { count })
    }
}
