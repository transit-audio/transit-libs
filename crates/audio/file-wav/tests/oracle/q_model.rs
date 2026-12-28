// Independent qualification oracle. This is test code, not a reader.
// Expected structure is calculated from authored fixture dimensions.

use core::ops::Range;

pub const MAX: u64 = u64::MAX;
pub const ESC: u32 = u32::MAX;
pub type Id = [u8; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Riff,
    Rf64,
    Bw64,
}

impl Family {
    pub fn id(self) -> Id {
        match self {
            Self::Riff => *b"RIFF",
            Self::Rf64 => *b"RF64",
            Self::Bw64 => *b"BW64",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Representation {
    UnsignedPcm,
    SignedPcm,
    Float,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub representation: Representation,
    pub channels: u16,
    pub rate: u32,
    pub stored: u16,
    pub valid: u16,
    pub stride: u16,
    pub byte_rate: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Product {
    Exact(u64),
    FieldOverflow(u64),
}

pub fn product(a: u64, b: u64, maximum: u64) -> Option<Product> {
    let n = a.checked_mul(b)?;
    Some(if n <= maximum { Product::Exact(n) } else { Product::FieldOverflow(n) })
}

pub fn pcm_bytes(bits: u16) -> Option<u16> {
    (1..=32).contains(&bits).then(|| bits.div_ceil(8))
}

pub fn layout(float: bool, channels: u16, rate: u32, width: u16, valid: Option<u16>) -> Option<Layout> {
    if channels == 0 || rate == 0 {
        return None;
    }
    let stored = if float {
        if !matches!(width, 32 | 64) || valid.is_some_and(|n| n != width) {
            return None;
        }
        width / 8
    } else {
        if let Some(v) = valid
            && (!matches!(width, 8 | 16 | 24 | 32) || v == 0 || v > width)
        {
            return None;
        }
        pcm_bytes(width)?
    };
    let stride = channels.checked_mul(stored)?;
    let byte_rate = rate.checked_mul(u32::from(stride))?;
    Some(Layout {
        representation: if float {
            Representation::Float
        } else if stored == 1 {
            Representation::UnsignedPcm
        } else {
            Representation::SignedPcm
        },
        channels,
        rate,
        stored,
        valid: valid.unwrap_or(width),
        stride,
        byte_rate,
    })
}

pub fn position(mask: u32, channel: u16) -> Option<u8> {
    let mut rank = 0u16;
    for bit in 0u8..32 {
        if mask & (1u32 << bit) != 0 {
            if rank == channel {
                return Some(bit);
            }
            rank += 1;
        }
    }
    None
}

pub fn form_end(base: u64, size: u64) -> Option<u64> {
    base.checked_add(8)?.checked_add(size)
}

pub fn child_end(header: u64, size: u64) -> Option<(u64, u64)> {
    let end = header.checked_add(8)?.checked_add(size)?;
    Some((end, end.checked_add(size & 1)?))
}

pub fn table_length(count: u32) -> u64 {
    28 + 12 * u64::from(count)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frames {
    pub whole: u64,
    pub remainder: u64,
}

pub fn frames(bytes: u64, stride: u16) -> Option<Frames> {
    let s = u64::from(stride);
    Some(Frames { whole: bytes.checked_div(s)?, remainder: bytes.checked_rem(s)? })
}

// The proved edge is the end of the connected component touching base.
// Disconnected intervals cannot provide evidence for the intervening gap.
pub fn covered(base: u64, evidence: &[Range<u64>]) -> u64 {
    let mut edge = base;
    loop {
        let mut next = edge;
        for r in evidence {
            if r.start <= edge && r.end > next {
                next = r.end;
            }
        }
        if edge == next {
            return edge;
        }
        edge = next;
    }
}

pub fn proved_audio(audio: Range<u64>, edge: u64) -> u64 {
    edge.min(audio.end).saturating_sub(audio.start)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Inline(u64),
    Dedicated(u64),
    Table { index: u32, offset: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub id: Id,
    pub occurrence: u64,
    pub header: Range<u64>,
    pub payload: Range<u64>,
    pub pad: Option<Range<u64>>,
    pub raw: u32,
    pub origin: Origin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub index: u32,
    pub id: Id,
    pub size: u64,
    pub at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assignment {
    Unique(u32),
    Absent,
    Ambiguous,
}

// A single assignment decision considers only unused exact-ID entries.
// Multiple candidates remain ambiguous even when their sizes agree.
pub fn assignment(id: Id, entries: &[Entry], used: &[u32]) -> Assignment {
    let mut answer = Assignment::Absent;
    for entry in entries {
        if entry.id == id && !used.contains(&entry.index) {
            if answer != Assignment::Absent {
                return Assignment::Ambiguous;
            }
            answer = Assignment::Unique(entry.index);
        }
    }
    answer
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    Value(u64),
    Unresolved,
}

pub fn fact_count(family: Family, raw: u32, ds_count: Option<u64>) -> Count {
    if raw != ESC {
        return Count::Value(u64::from(raw));
    }
    match (family, ds_count) {
        (Family::Rf64, Some(n)) => Count::Value(n),
        _ => Count::Unresolved,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Dimension {
    Windows,
    Seeks,
    Travel,
    Extent,
    Chunks,
    Entries,
    Descriptors,
    Metadata,
    RequestedFrames,
    OfferedBytes,
    Scratch,
    Examined,
    Bypassed,
    Findings,
    Work,
}

pub const ORDER: [Dimension; 15] = [
    Dimension::Windows,
    Dimension::Seeks,
    Dimension::Travel,
    Dimension::Extent,
    Dimension::Chunks,
    Dimension::Entries,
    Dimension::Descriptors,
    Dimension::Metadata,
    Dimension::RequestedFrames,
    Dimension::OfferedBytes,
    Dimension::Scratch,
    Dimension::Examined,
    Dimension::Bypassed,
    Dimension::Findings,
    Dimension::Work,
];

pub const INSPECTION: [Dimension; 11] = [
    Dimension::Windows,
    Dimension::Extent,
    Dimension::Chunks,
    Dimension::Entries,
    Dimension::Descriptors,
    Dimension::Metadata,
    Dimension::Scratch,
    Dimension::Examined,
    Dimension::Bypassed,
    Dimension::Findings,
    Dimension::Work,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meter(pub [u64; 15]);

impl Meter {
    pub const ZERO: Self = Self([0; 15]);
    pub const OPEN: Self = Self([MAX; 15]);

    pub fn get(self, d: Dimension) -> u64 {
        self.0[d as usize]
    }

    pub fn set(&mut self, d: Dimension, n: u64) {
        self.0[d as usize] = n;
    }

    pub fn with(mut self, d: Dimension, n: u64) -> Self {
        self.set(d, n);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub dimension: Dimension,
    pub used: u64,
    pub additional: u64,
    pub ceiling: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reservation {
    Admitted(Meter),
    Range,
    Refused(Refusal),
}

// Validate arithmetic for all applicable increments before comparing limits.
// The original usage remains unchanged on every rejected reservation.
pub fn reserve(used: Meter, additional: Meter, limit: Meter) -> Reservation {
    let mut result = used;
    for d in ORDER {
        let Some(n) = used.get(d).checked_add(additional.get(d)) else {
            return Reservation::Range;
        };
        result.set(d, n);
    }
    for d in ORDER {
        if additional.get(d) != 0 && result.get(d) > limit.get(d) {
            return Reservation::Refused(Refusal { dimension: d, used: used.get(d), additional: additional.get(d), ceiling: limit.get(d) });
        }
    }
    Reservation::Admitted(result)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub windows: u64,
    pub seeks: u64,
    pub examined: u64,
    pub bypassed: u64,
    pub headers: u64,
    pub entries: u64,
    pub descriptors: u64,
    pub comparisons: u64,
    pub findings: u64,
}

impl Work {
    pub fn total(self) -> Option<u64> {
        [self.windows, self.seeks, self.examined, self.bypassed, self.headers, self.entries, self.descriptors, self.comparisons, self.findings]
            .into_iter()
            .try_fold(0u64, u64::checked_add)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub origin: u64,
    pub stride: u16,
    pub first: u64,
    pub end: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Reversed,
    Misaligned,
    Outside,
    PastEnd,
    WrongWindow,
    Capacity,
    Range,
}

impl Selection {
    pub fn new(origin: u64, stride: u16, declared_end: u64, proved_end: u64, low: u64, high: u64) -> Result<Self, Fault> {
        if low > high {
            return Err(Fault::Reversed);
        }
        if stride == 0 || low < origin || high > declared_end.min(proved_end) {
            return Err(Fault::Outside);
        }
        let a = low - origin;
        let b = high - origin;
        let s = u64::from(stride);
        if !a.is_multiple_of(s) || !b.is_multiple_of(s) {
            return Err(Fault::Misaligned);
        }
        Ok(Self { origin, stride, first: a / s, end: b / s })
    }

    pub fn at(self, frame: u64) -> Result<u64, Fault> {
        frame.checked_mul(u64::from(self.stride)).and_then(|bytes| self.origin.checked_add(bytes)).ok_or(Fault::Range)
    }

    pub fn request(self, start: u64, count: u64) -> Result<(), Fault> {
        let end = start.checked_add(count).ok_or(Fault::Range)?;
        if start < self.first || start > self.end || end > self.end {
            return Err(Fault::PastEnd);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub selection: Selection,
    pub next: u64,
    pub pending: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub consumed: u64,
    pub delivered: u64,
    pub staged: Option<Range<u64>>,
    pub direct: Option<Range<u64>>,
    pub after: Cursor,
    pub required: u64,
}

impl Cursor {
    pub fn begin(selection: Selection) -> Self {
        Self { selection, next: selection.first, pending: 0 }
    }

    pub fn required(self) -> Result<u64, Fault> {
        self.selection.at(self.next)?.checked_add(u64::from(self.pending)).ok_or(Fault::Range)
    }

    pub fn seek(self, target: u64) -> Result<(Self, u64), Fault> {
        self.selection.request(target, 0)?;
        let distance = self.required()?.abs_diff(self.selection.at(target)?);
        Ok((Self { selection: self.selection, next: target, pending: 0 }, distance))
    }

    // Pure interval algebra for an admitted request.
    //
    // A cursor owns one staging stride. Completing a previously pending
    // frame occupies that stride for the lifetime of the returned borrow.
    // Further whole frames can be borrowed directly from the input.
    // Any subsequent incomplete suffix must remain available to the caller.
    //
    // When no staged frame is returned, the staging stride is available
    // for a new or continuing incomplete prefix.
    pub fn take(self, start: u64, count: u64, capacity: u64, offered: u64) -> Result<Delivery, Fault> {
        self.selection.request(self.next, count)?;
        let required = self.required()?;
        if count != 0 && start != required {
            return Err(Fault::WrongWindow);
        }
        if count != 0 && capacity == 0 {
            return Err(Fault::Capacity);
        }

        let s = u64::from(self.selection.stride);
        let p = u64::from(self.pending);

        // The requested frame count and caller capacity establish the
        // furthest permissible whole-frame boundary.
        let maximum = count.min(capacity).checked_mul(s).ok_or(Fault::Range)?;
        let candidate = offered.min(maximum.saturating_sub(p));
        let available = p.checked_add(candidate).ok_or(Fault::Range)?;

        // Complete frames are independent of whether a trailing fragment
        // can be retained in this delivery.
        let delivered = available / s;
        let remainder = available % s;
        let returns_staged = p != 0 && delivered != 0;

        // If staging is borrowed by a completed frame, cut exactly after
        // the last complete frame. In that case the remainder consists
        // entirely of newly offered bytes and is safe to subtract.
        let deferred = if returns_staged { remainder } else { 0 };
        let consumed = candidate.checked_sub(deferred).ok_or(Fault::Range)?;
        let pending = if returns_staged { 0 } else { remainder };

        let next = self.next.checked_add(delivered).ok_or(Fault::Range)?;
        let after = Self { selection: self.selection, next, pending: pending as u16 };

        let staged = if returns_staged {
            let boundary = self.next.checked_add(1).ok_or(Fault::Range)?;
            Some(self.selection.at(self.next)?..self.selection.at(boundary)?)
        } else {
            None
        };

        let direct_first = self.next.checked_add(u64::from(returns_staged)).ok_or(Fault::Range)?;
        let direct = if direct_first < next { Some(self.selection.at(direct_first)?..self.selection.at(next)?) } else { None };

        // The next submission starts at the first unconsumed source byte.
        // This independently checks agreement between absolute cursor
        // geometry and the consumption cut calculated above.
        let resume = required.checked_add(consumed).ok_or(Fault::Range)?;
        assert_eq!(after.required()?, resume);

        if deferred != 0 {
            assert!(returns_staged);
            assert!(deferred < s);
            assert_eq!(after.pending, 0);
            assert_eq!(resume, self.selection.at(next)?);
            assert_eq!(candidate - consumed, deferred);
        }

        Ok(Delivery { consumed, delivered, staged, direct, after, required: resume })
    }
}
