//! Bounded native FLAC inspection and exact integer decoding and encoding.
//!
//! Inspect metadata headers with [Inspection], validate payloads separately
//! with [validate_metadata], then supply one or more frames at a time to
//! [Decoder::decode]. Samples retain their encoded channel order.
//! Use [verify] for full seek table and optional digest checks. [Cursor]
//! supports bounded random access without whole-stream verification.
#![doc = include_str!("../README.md")]
#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod audio_digest;
mod frame;
mod metadata;
mod subframe;
mod writer;
pub use frame::{Blocking, Decoder, Frame};
pub use metadata::{Inspect, Inspection, Span, StreamInfo, Tags, prefix42, validate_metadata};
pub use subframe::{Kind, Subframe};
pub use writer::*;

/// Explicit limits for one metadata region and each individual frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Cumulative metadata bytes including headers, excluding marker.
    pub metadata_bytes: u64,
    /// Maximum count including STREAMINFO.
    pub metadata_blocks: u32,
    /// Maximum size of each frame including both checksums.
    pub frame_bytes: usize,
    /// Maximum bit advances per frame including padding and checksums.
    pub work: u64,
}

/// Limit that prevented further progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counter {
    /// Metadata span.
    MetadataBytes,
    /// Metadata block count.
    MetadataBlocks,
    /// Encoded bytes per frame.
    FrameBytes,
    /// Bit advances per frame.
    FrameWork,
    /// Issued reads.
    Requests,
    /// Total requested bytes.
    Bytes,
    /// Total operation work.
    Work,
    /// Candidate frame starts.
    Candidates,
    /// Largest addressable contiguous window.
    AddressSpace,
}
fn limited(byte: u64, bit: u8, counter: Counter) -> Fault {
    Fault { counter: Some(counter), ..fault("B.Budget", byte, bit) }
}
/// A refusal with an absolute location relative to the supplied stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Fault {
    /// Depleted limit for B.Budget only.
    pub counter: Option<Counter>,
    /// Rule identifier. For NeedMore, retry with more data from the same origin.
    pub rule: &'static str,
    /// Zero-based byte offset.
    pub byte: u64,
    /// Bit offset counting from the high bit.
    pub bit: u8,
    /// Zero-based encoded subframe index for faults within a subframe.
    pub channel: Option<u8>,
    /// STREAMINFO mismatch value, total tag bytes or zero-based table entry index.
    pub declared: Option<u64>,
    /// Frame value on a property mismatch or the exclusive absolute byte
    /// offset returned by [Fault::short_frame_end] for a refused short block.
    pub observed: Option<u64>,
}
impl Fault {
    /// Exclusive absolute end of a CRC-checked short frame refused because
    /// bytes follow it. Inspect the suffix before explicitly retrying with
    /// a shorter native extent. Oversized frames have no such end.
    pub fn short_frame_end(&self) -> Option<u64> {
        match self.rule {
            "F.BlockMin" | "F.FixedSize" => self.observed,
            _ => None,
        }
    }

    fn values(mut self, a: u64, b: u64) -> Self {
        self.declared = Some(a);
        self.observed = Some(b);
        self
    }
}

fn fault(rule: &'static str, byte: u64, bit: u8) -> Fault {
    Fault { rule, byte, bit, counter: None, channel: None, declared: None, observed: None }
}
type Read<T> = Result<T, Fault>;
pub use frame::operation::*;
