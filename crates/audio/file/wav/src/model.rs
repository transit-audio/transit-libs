//! Public evidence records. Optional fields remain absent until established.

use crate::{Arithmetic, Refusal, Usage};

/// Exact four-byte wire identifier.
pub type Id = [u8; 4];

/// Opaque caller-supplied identity. Equal values must describe the same
/// immutable source revision throughout inspection and access.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Revision(pub u64);

/// Absolute half-open byte interval.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    pub start: u64,
    pub end: u64,
}

impl Span {
    /// Length in bytes, or absence for reversed endpoints.
    pub const fn len(self) -> Option<u64> {
        self.end.checked_sub(self.start)
    }

    /// Whether both endpoints coincide.
    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }
}

/// One observed unsigned field and its original absolute byte offset.
/// The field width is given by the Rust integer type.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Field<T> {
    pub at: u64,
    pub value: T,
}

/// Recognized outer family or the literal unsupported bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Family {
    Riff,
    Rf64,
    Bw64,
    Other(Id),
}

/// Origin of a resolved byte length.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum SizeSource {
    Inline,
    Form64,
    Data64,
    Table(u32),
}

/// Resolved payload length in bytes, excluding padding.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Size {
    pub bytes: u64,
    pub source: SizeSource,
    pub at: u64,
}

/// Encoded representation. No decoding or routing is performed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Representation {
    UnsignedPcm,
    SignedPcm,
    Float,
}

/// Verified fixed-width layout.
/// `stored_bytes` is per channel sample. `stride` is bytes per frame.
/// `valid_bits` is significant precision. Rate is frames per second.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Layout {
    pub representation: Representation,
    pub stored_bytes: u8,
    pub valid_bits: u16,
    pub channels: u16,
    pub rate: u32,
    pub stride: u16,
    pub mask: Option<u32>,
}

impl Layout {
    /// Return the zero-based mask bit associated with an original
    /// zero-based channel. Missing, zero or exhausted masks return None.
    /// Excess positions above the channel count are ignored.
    pub fn position(&self, channel: u16) -> Option<u8> {
        if channel >= self.channels {
            return None;
        }
        let mut mask = self.mask?;
        let mut index = 0u16;
        while mask != 0 {
            let bit = mask.trailing_zeros() as u8;
            if index == channel {
                return Some(bit);
            }
            mask &= mask - 1;
            index += 1;
        }
        None
    }
}

/// Raw format fields. Offsets are absolute. `extra` is the declared
/// uninterpreted suffix after the format fields recognized by this reader.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Format {
    pub tag: Option<Field<u16>>,
    pub channels: Option<Field<u16>>,
    pub rate: Option<Field<u32>>,
    pub byte_rate: Option<Field<u32>>,
    pub alignment: Option<Field<u16>>,
    pub bits: Option<Field<u16>>,
    pub extension: Option<Field<u16>>,
    pub valid: Option<Field<u16>>,
    pub mask: Option<Field<u32>>,
    pub subtype: Option<Field<[u8; 16]>>,
    pub extra: Option<Span>,
    pub layout: Option<Layout>,
}

impl Format {
    /// Empty field record for caller-owned storage.
    pub const EMPTY: Self = Self {
        tag: None,
        channels: None,
        rate: None,
        byte_rate: None,
        alignment: None,
        bits: None,
        extension: None,
        valid: None,
        mask: None,
        subtype: None,
        extra: None,
        layout: None,
    };
}

/// Whole frames and remaining bytes for one independently measured extent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Frames {
    pub complete: u64,
    pub remainder: u16,
}

impl Frames {
    pub(crate) fn from_bytes(bytes: u64, stride: u16) -> Self {
        let s = u64::from(stride);
        Self { complete: bytes / s, remainder: (bytes % s) as u16 }
    }
}

/// One top-level child in physical order. `occurrence` starts at zero
/// separately for every identifier. `header` and `proved` contain only
/// established bytes. `payload` and `pad` describe resolved declarations.
/// `pad_proved` distinguishes coverage from observation of its value.
/// Raw metadata can be addressed with `payload` and `proved`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Descriptor {
    pub id: Id,
    pub occurrence: u64,
    pub header: Span,
    pub inline: Option<Field<u32>>,
    pub size: Option<Size>,
    pub payload: Option<Span>,
    pub proved: Option<Span>,
    pub pad: Option<Span>,
    pub pad_proved: bool,
    pub pad_value: Option<u8>,
    pub format: Option<Format>,
    pub fact: Option<Field<u32>>,
    pub fact_resolved: Option<u64>,
    pub list_type: Option<Field<Id>>,
    pub opaque: Option<Span>,
    pub declared_frames: Option<Frames>,
    pub proved_frames: Option<Frames>,
}

impl Descriptor {
    /// Initializer for unoccupied caller descriptor slots.
    pub const EMPTY: Self = Self {
        id: [0; 4],
        occurrence: 0,
        header: Span { start: 0, end: 0 },
        inline: None,
        size: None,
        payload: None,
        proved: None,
        pad: None,
        pad_proved: false,
        pad_value: None,
        format: None,
        fact: None,
        fact_resolved: None,
        list_type: None,
        opaque: None,
        declared_frames: None,
        proved_frames: None,
    };
}

/// Extended-size table entry in original order. Its identifier and size
/// have distinct field offsets. An incomplete entry may lack its size.
/// `assigned` is the absolute child header offset using this entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Entry {
    pub index: u32,
    pub id: Field<Id>,
    pub size: Option<Field<u64>>,
    pub assigned: Option<u64>,
}

impl Entry {
    /// Initializer for unoccupied table slots.
    pub const EMPTY: Self = Self { index: 0, id: Field { at: 0, value: [0; 4] }, size: None, assigned: None };
}

/// Leading extended declaration. BW64 reserved bytes have a location
/// only and never contribute a count or a diagnostic.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Extended {
    pub form: Option<Field<u64>>,
    pub data: Option<Field<u64>>,
    pub count: Option<Field<u64>>,
    pub reserved: Option<Span>,
    pub entries: Option<Field<u32>>,
}

impl Extended {
    pub(crate) const EMPTY: Self = Self { form: None, data: None, count: None, reserved: None, entries: None };
}

/// Distinct structural and profile conditions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Reason {
    Family,
    FormType,
    SmallForm,
    FormPastEnd,
    Trailer,
    RiffFormEscape,
    RiffChildEscape,
    ShortHeader,
    ChildOverrun,
    MissingPad,
    TruncatedFamily,
    TruncatedFormSize,
    TruncatedType,
    TruncatedHeader,
    TruncatedPayload,
    TruncatedPad,
    MissingDs64,
    LateDs64,
    RepeatedDs64,
    ShortDs64,
    Ds64Length,
    Ds64Escape,
    OuterMarker,
    DataMarker,
    FormConflict,
    DataConflict,
    UnresolvedSize,
    AmbiguousSize,
    UnusedEntry,
    MissingFormat,
    MissingData,
    RepeatedFormat,
    RepeatedData,
    Reversed,
    Segmented,
    ShortFormat,
    PartialExtension,
    ExtensionOverrun,
    ShortExtensible,
    ShortExtensibleExtension,
    UnsupportedTag,
    UnsupportedSubtype,
    UnsupportedWidth,
    Bw64Representation,
    InvalidPrecision,
    ZeroChannels,
    ZeroRate,
    ZeroAlignment,
    ZeroWidth,
    AlignmentOverflow,
    AlignmentMismatch,
    ByteRateOverflow,
    ByteRateMismatch,
    MaskRange,
    IncompleteFrame,
    ShortFact,
    RepeatedFact,
    MissingFact,
    MissingFloatFact,
    UnresolvedFact,
    CountConflict,
    FactFrames,
    ExtendedFrames,
}

/// Original or expected evidence attached to a finding.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Value {
    None,
    Number(u64),
    Id(Id),
    Subtype([u8; 16]),
    Range(u64, u64),
}

/// A finding points to the original offending field when available.
/// Missing children point to the completed form boundary. An occurrence
/// is local to `id`. Table findings use the original table index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Finding {
    pub reason: Reason,
    pub at: u64,
    pub id: Option<Id>,
    pub occurrence: Option<u64>,
    pub observed: Value,
    pub required: Value,
}

impl Finding {
    /// Initializer for unused destination slots.
    pub const EMPTY: Self = Self { reason: Reason::Family, at: 0, id: None, occurrence: None, observed: Value::None, required: Value::None };
}

/// Unchecked scope at the next cut point.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Scope {
    Family,
    OuterSize,
    FormType,
    ChildHeader,
    Payload,
    Pad,
    Extended,
    Format,
    Fact,
    ListType,
    FinalChecks,
    SourceEnd,
    Finished,
}

/// Missing evidence may require readable bytes, confirmation of presence,
/// or a statement about the exclusive source end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Need {
    Bytes(Span),
    Presence(Span),
    End(u64),
}

/// A terminal inspection stop preserves the evidence already admitted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Stop {
    Partial,
    Unresolved,
    Cancelled,
    Io,
    PromisedBytes,
    Refused(Refusal),
    Arithmetic(Arithmetic),
}

/// Current inspection result. `Complete` can include findings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Need(Need),
    Stopped(Stop),
    Complete,
}

/// Caller submission failures. Invalid submissions do not change the
/// current field or consume bytes. A wrong window is an admitted attempt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum InputError {
    Stale,
    State,
    Reversed,
    WrongWindow(Need),
    Contradiction,
    Arithmetic(Arithmetic),
}

/// A copyable report snapshot. All byte positions are absolute.
/// `covered` is the continuously established source prefix.
/// `walked` is the prefix visited by the structural walk.
/// `stop` is the next unread structural position.
/// `retained` is occupied finding storage. Descriptor and table counts
/// are occupied caller slots. `omitted` counts all unretained findings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Report {
    pub revision: Revision,
    pub base: u64,
    pub end: Option<u64>,
    pub family: Option<Field<Family>>,
    pub inline: Option<Field<u32>>,
    pub form_type: Option<Field<Id>>,
    pub size: Option<Size>,
    pub form: Option<Span>,
    pub covered: Span,
    pub walked: Span,
    pub trailer: Option<Span>,
    pub extended: Extended,
    pub layout: Option<Layout>,
    pub audio: Option<Span>,
    pub proved_audio: Option<Span>,
    pub declared_frames: Option<Frames>,
    pub proved_frames: Option<Frames>,
    pub stop: u64,
    pub scope: Scope,
    pub status: Status,
    pub descriptors: usize,
    pub entries: usize,
    pub retained: usize,
    pub omitted: u64,
    pub total: u64,
    pub usage: Usage,
}

impl Report {
    /// True only for a complete, fully covered, end-confirmed walk with
    /// zero findings and an established fixed-width audio layout.
    pub fn clean(&self) -> bool {
        self.status == Status::Complete
            && self.total == 0
            && self.end.is_some()
            && self.form.is_some_and(|s| self.covered.end >= s.end)
            && self.layout.is_some()
            && self.audio.is_some()
            && self.audio == self.proved_audio
    }
}

/// A readable contiguous window. The slice begins at `at` and remains
/// borrowed only for the call or any returned direct frame span.
#[derive(Clone, Copy, Debug)]
pub struct Window<'a> {
    pub revision: Revision,
    pub at: u64,
    pub bytes: &'a [u8],
}
