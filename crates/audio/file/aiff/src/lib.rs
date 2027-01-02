//! Allocation-free AIFF and AIFF-C inspection, sample access and fresh export.
//!
//! Feed an [Inspector] successive requested ranges from one stable source.
//! Use its [Layout] to start a [Reader] with a caller-owned frame buffer.
//! [Writer] creates a new file without preserving any optional metadata.
//! Keep application I/O, seeking and finalization outside realtime callbacks.
//! Policies are per session. Retain each session across refills and retries.
//! Usage is available even after errors. Scratch measures variable workspace
//! and fixed staging arrays, excluding session fields and input/output slices.

#![no_std]
#![forbid(unsafe_code)]

use core::ops::Range;

mod inspect;
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod reader_guide {}
mod read;
mod write;
pub use inspect::*;
pub use read::*;
pub use write::*;

/// Caller-assigned identity of an immutable source revision. Equal tokens
/// must refer to the same source and contents, even across cache hits.
/// Reusing a token for changed bytes defeats stale input detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revision(pub u64);

impl Revision {
    fn check(self, supplied: Self) -> Result<()> {
        if self != supplied {
            return Err(Error::Stale);
        }
        Ok(())
    }
}

/// Bytes returned by the source at an absolute byte offset, tagged with
/// the revision they came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window<'a> {
    pub revision: Revision,
    pub at: u64,
    pub bytes: &'a [u8],
}

/// File length field interpretation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeMode {
    Strict,
    Unsigned,
}

/// Explicit ceilings and identically shaped usage counters. Extent (exclusive
/// end), channels, frames, block bytes and scratch bytes are peaks. Other fields
/// accumulate. Inspected counts examined source or export input bytes, skipped
/// counts bypassed ranges (including seek jumps). Requests count submitted
/// source windows. Work charges operation steps and byte processing.
/// Metadata counts optional child bodies and one descriptor per optional chunk.
/// Frames bounds the file frame count, including on reader construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resources {
    pub extent: u64,
    pub inspected: u64,
    pub skipped: u64,
    pub chunks: u64,
    pub metadata_bytes: u64,
    pub descriptors: u64,
    pub requests: u64,
    pub channels: u64,
    pub frames: u64,
    pub block_bytes: u64,
    pub scratch: u64,
    pub work: u64,
}

/// Caller-selected maximum usage.
pub type Limits = Resources;

/// Source position and minimum remaining bytes for the current field or frame.
/// Smaller nonempty windows also make progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    pub offset: u64,
    pub bytes: u64,
}

/// Structural field or condition responsible for a format error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Form,
    Container,
    Child,
    Common,
    Version,
    Sound,
    Channels,
    Precision,
    Rate,
    Description,
    Offset,
    Payload,
    Duplicate,
    Missing,
}

/// Byte-level failure. Source I/O belongs to the caller. Feed only bytes
/// successfully obtained, and confirm an end only for actual EOF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Revision mismatch. Retry with matching input without losing progress.
    /// If the source changed, discard the old layout and reader and inspect again.
    Stale,
    Limit {
        resource: &'static str,
        limit: u64,
        used: u64,
        required: u64,
    },
    Arithmetic,
    UnsignedRequired {
        offset: u64,
    },
    Malformed {
        field: Field,
        offset: u64,
    },
    UnsupportedVersion(u32),
    UnsupportedEncoding([u8; 4]),
    SubnormalRate,
    Truncated(Need),
    WrongOffset {
        expected: u64,
    },
    Capacity {
        required: u64,
    },
    Shape,
    Closed,
}

type Result<T> = core::result::Result<T, Error>;

fn add(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b).ok_or(Error::Arithmetic)
}

#[derive(Clone, Copy)]
struct Meter {
    limit: Limits,
    used: Resources,
}

macro_rules! counters {
    ($($name:ident),*) => {
        $(fn $name(&mut self, required: u64) -> Result<()> {
            let limit = self.limit.$name;
            let used = &mut self.used.$name;
            if required > limit {
                return Err(Error::Limit { resource: stringify!($name), limit, used: *used, required });
            }
            *used = (*used).max(required);
            Ok(())
        })*
    };
}

impl Meter {
    fn new(limit: Limits) -> Self {
        Self {
            limit,
            used: Resources {
                extent: 0,
                inspected: 0,
                skipped: 0,
                chunks: 0,
                metadata_bytes: 0,
                descriptors: 0,
                requests: 0,
                channels: 0,
                frames: 0,
                block_bytes: 0,
                scratch: 0,
                work: 0,
            },
        }
    }
    counters!(extent, inspected, skipped, chunks, metadata_bytes, descriptors, requests, channels, frames, block_bytes, scratch, work);

    fn step(&mut self) -> Result<()> {
        self.work(add(self.used.work, 1)?)
    }

    fn window(&mut self, n: u64) -> Result<()> {
        self.step()?;
        self.requests(add(self.used.requests, 1)?)?;
        self.block_bytes(n)
    }

    fn examine(&mut self, n: u64) -> Result<()> {
        self.work(add(self.used.work, n)?)?;
        self.inspected(add(self.used.inspected, n)?)
    }
}

/// Original big-endian extended number, guaranteed positive and normal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate([u8; 10]);

/// Failure of the exact integral-Hz view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HzError {
    Fractional,
    Overflow,
}

impl Rate {
    /// Exact file representation.
    pub fn bytes(self) -> [u8; 10] {
        self.0
    }

    /// Returns (M, k) such that the value in Hz is M times two to the k.
    pub fn parts(self) -> (u64, i32) {
        let mut m = [0; 8];
        m.copy_from_slice(&self.0[2..]);
        (u64::from_be_bytes(m), i32::from(u16::from_be_bytes([self.0[0], self.0[1]])) - 16446)
    }

    /// No rounding, including for rates indistinguishable in binary64.
    pub fn hz(self) -> core::result::Result<u32, HzError> {
        let (m, k) = self.parts();
        if k >= 0 {
            return Err(HzError::Overflow);
        }
        let shift = k.unsigned_abs();
        if shift > m.trailing_zeros() {
            return Err(HzError::Fractional);
        }
        u32::try_from(m >> shift).map_err(|_| HzError::Overflow)
    }
}

/// Container family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Aiff,
    Aifc,
}

/// Channel sample representation. Floating words are big endian.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    SignedBig,
    SignedLittle,
    Float32,
    Float64,
}

/// Absolute half-open byte ranges. The chunk range includes its header and
/// excludes the external pad. Slack is excluded from frame access.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sound {
    pub chunk: Range<u64>,
    pub offset_bytes: Range<u64>,
    pub audio: Range<u64>,
    pub slack: Range<u64>,
    pub pad: Range<u64>,
    pub block_size: u32,
}

/// Validated structural description. Speaker assignments are unknown in this
/// profile. A consumer can pair independent assignments with [Layout::indices].
/// Keep fields immutable when constructing readers.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Layout {
    revision: Revision,
    pub container: Container,
    pub version: Option<u32>,
    pub code: Option<[u8; 4]>,
    pub encoding: Encoding,
    pub precision: u8,
    pub sample_bytes: u8,
    pub rate: Rate,
    pub channels: u16,
    pub frames: u32,
    pub stride: u32,
    pub sound: Option<Sound>,
    pub form_end: u64,
    pub unsigned_required: bool,
    /// Sequential access requires replay of sample data passed during inspection.
    pub sound_before_common: bool,
}

impl Layout {
    /// The source revision inspected to produce this layout.
    pub fn revision(&self) -> Revision {
        self.revision
    }

    /// Zero-based interleaving order.
    pub fn indices(&self) -> Range<u16> {
        0..self.channels
    }
    /// Exact seconds expressed as numerator frames divided by denominator Hz.
    pub fn duration(&self) -> (u32, Rate) {
        (self.frames, self.rate)
    }
}
