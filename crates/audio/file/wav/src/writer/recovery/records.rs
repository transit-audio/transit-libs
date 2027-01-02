//! Fixed WAVE publication bodies and process-failure selection.
#![forbid(unsafe_code)]

#[cfg(test)]
mod pins;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Key {
    pub id: [u8; 16],
    pub generation: u64,
    pub digest: [u8; 32],
    pub max: u32,
    pub header: u64,
    pub stride: u64,
    pub frames: u64,
    pub extent: u64,
    pub bases: [u64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Slot<'a> {
    pub marker: Option<u8>,
    pub body: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Record {
    pub sequence: u64,
    pub frames: u64,
    pub end: u64,
}

/// Independent evidence of delivered acknowledgments in complete frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ack {
    /// No established count.
    Unknown,
    /// Acknowledgments cover at least this many frames.
    AtLeast(u64),
    /// Last delivered cumulative count.
    Exact(u64),
}

/// Independent evidence of the sole possible unacknowledged submission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    /// An append may be outstanding.
    Unknown,
    /// No append is outstanding.
    None,
    /// A known append whose publication must be checked.
    Append {
        /// Count before submission.
        start: u64,
        /// Complete frames submitted.
        frames: u32,
    },
}

/// Caller evidence retained independently of both recovery slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct History {
    /// Delivered acknowledgments.
    pub ack: Ack,
    /// Outstanding transaction evidence.
    pub pending: Pending,
}

/// Exposure under the process-failure assumptions, before certification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exposure {
    /// Every admitted frame is represented.
    Whole,
    /// Exactly this many pending frames were unpublished.
    Missing(u32),
    /// Between zero and this many frames may be missing.
    Uncertain(u32),
    /// The ordinary pending-frame bound does not apply to a salvaged copy.
    Unverified,
}

/// Delivered frames absent from the reconstructed prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcknowledgedLoss {
    /// Exact difference from the last delivered receipt.
    Exact(u64),
    /// Minimum difference established by a lower bound on delivery.
    AtLeast(u64),
}

/// Evidence accompanying an unverified prefix. Preserve both original objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Salvage {
    /// First failure of strict selection, including its location.
    pub issue: Issue,
    /// Published envelope independently found damaged, if any.
    pub damaged: Option<Issue>,
    /// Frame count of the supporting publication.
    pub claimed_frames: u64,
    /// Claimed frames missing or incomplete in the source.
    pub short_frames: u64,
    /// Frames by which a pending start exceeds the publication's claim.
    /// Zero otherwise. This gap alone proves no acknowledged loss.
    pub pending_ahead: u64,
    /// Loss proved by a receipt exceeding the reconstructed count.
    pub acknowledged_loss: Option<AcknowledgedLoss>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Selected {
    pub slot: usize,
    pub record: Record,
    pub exposure: Exposure,
}

/// First failed recovery record or history check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Missing or unsupported publication byte.
    Marker,
    /// Published body has the wrong size.
    Body,
    /// Unrecognized signature.
    Magic,
    /// Unsupported wire version.
    Version,
    /// Declared slot length differs from 97.
    Length,
    /// Body checksum mismatch.
    Crc,
    /// Take identifier mismatch.
    Id,
    /// Generation is zero or newer than the binding.
    Generation,
    /// Transaction maximum is zero or disagrees with the current binding.
    Maximum,
    /// Current template digest mismatch.
    Digest,
    /// Sequence and frame count disagree about initial state.
    Pairing,
    /// Count is unreachable or exceeds the creation limit.
    Count,
    /// Unpadded audio end is inconsistent or unavailable.
    End,
    /// Padded reconstruction exceeds the creation limit.
    Extent,
    /// Neither slot holds a current publication.
    NoCurrent,
    /// Equal sequences disagree.
    Duplicate,
    /// Distinct sequences are nonconsecutive.
    Gap,
    /// Adjacent counts violate the transaction bounds.
    Increase,
    /// Selected count contradicts delivered acknowledgments.
    Acknowledgment,
    /// Outstanding transaction evidence is inconsistent.
    Pending,
}

/// Location and numerical evidence for a selection failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Issue {
    /// Failed check.
    pub fault: Fault,
    /// Zero-based slot when attributable.
    pub slot: Option<usize>,
    /// Absolute recovery store byte position when attributable.
    pub offset: Option<u64>,
    /// Observed value when representable, with byte strings read little endian.
    pub observed: Option<u128>,
    /// Expected value or violated boundary when available.
    pub required: Option<u128>,
}

fn crc32c(bytes: &[u8]) -> u32 {
    let mut state = u32::MAX;
    for &byte in bytes {
        state ^= u32::from(byte);
        for _ in 0..8 {
            let feedback = if state & 1 == 0 { 0 } else { 0x82f6_3b78 };
            state = (state >> 1) ^ feedback;
        }
    }
    !state
}

/// Encode a validated proposal. Publication requires a separate marker write.
pub(super) fn encode(key: Key, record: Record) -> [u8; 96] {
    let mut bytes = [0; 96];
    bytes[..4].copy_from_slice(b"WRCP");
    bytes[4..6].copy_from_slice(&1u16.to_le_bytes());
    bytes[6..8].copy_from_slice(&97u16.to_le_bytes());
    bytes[8..24].copy_from_slice(&key.id);
    bytes[24..32].copy_from_slice(&key.generation.to_le_bytes());
    bytes[32..64].copy_from_slice(&key.digest);
    bytes[64..72].copy_from_slice(&record.sequence.to_le_bytes());
    bytes[72..80].copy_from_slice(&record.frames.to_le_bytes());
    bytes[80..88].copy_from_slice(&record.end.to_le_bytes());
    bytes[88..92].copy_from_slice(&key.max.to_le_bytes());
    let checksum = crc32c(&bytes[..92]);
    bytes[92..].copy_from_slice(&checksum.to_le_bytes());
    bytes
}

impl Key {
    fn issue(self, slot: usize, field: u64, fault: Fault) -> Issue {
        Issue { fault, slot: Some(slot), offset: self.bases[slot].checked_add(field), observed: None, required: None }
    }

    // Two u64 factors plus a u64 header always fit in u128.
    fn end(self, frames: u64) -> u128 {
        u128::from(self.header) + u128::from(frames) * u128::from(self.stride)
    }
}

impl Issue {
    fn values(self, observed: impl Into<u128>, required: impl Into<u128>) -> Self {
        Self { observed: Some(observed.into()), required: Some(required.into()), ..self }
    }
}

fn boundary(sequence: u64, frames: u64, key: Key) -> Option<u128> {
    let upper = (u128::from(sequence) * u128::from(key.max)).min(u128::from(key.frames));
    if frames < sequence {
        Some(sequence.into())
    } else if u128::from(frames) > upper {
        Some(upper)
    } else {
        None
    }
}

fn decode(key: Key, audio_len: u64, index: usize, slot: Slot<'_>) -> Result<Option<Record>, Issue> {
    let at = |field, fault| key.issue(index, field, fault);
    match slot.marker {
        Some(0) => return Ok(None),
        Some(0xa5) => {}
        other => {
            return Err(Issue { observed: other.map(u128::from), ..at(96, Fault::Marker) });
        }
    }
    let body = slot.body;
    if body.len() != 96 {
        let absent = if body.len() < 96 { body.len() as u64 } else { 0 };
        return Err(at(absent, Fault::Body).values(body.len() as u128, 96u8));
    }

    // Every range below is fixed and covered by the exact body length check.
    let magic = u32::from_le_bytes(body[..4].try_into().unwrap());
    if magic != u32::from_le_bytes(*b"WRCP") {
        return Err(at(0, Fault::Magic).values(magic, u32::from_le_bytes(*b"WRCP")));
    }
    let version = u16::from_le_bytes(body[4..6].try_into().unwrap());
    if version != 1 {
        return Err(at(4, Fault::Version).values(version, 1u16));
    }
    let length = u16::from_le_bytes(body[6..8].try_into().unwrap());
    if length != 97 {
        return Err(at(6, Fault::Length).values(length, 97u16));
    }
    let stored = u32::from_le_bytes(body[92..96].try_into().unwrap());
    let computed = crc32c(&body[..92]);
    if stored != computed {
        return Err(at(92, Fault::Crc).values(stored, computed));
    }
    if body[8..24] != key.id {
        let id = u128::from_le_bytes(body[8..24].try_into().unwrap());
        return Err(at(8, Fault::Id).values(id, u128::from_le_bytes(key.id)));
    }
    let generation = u64::from_le_bytes(body[24..32].try_into().unwrap());
    if generation == 0 || generation > key.generation {
        let limit = if generation == 0 { 1 } else { key.generation };
        return Err(at(24, Fault::Generation).values(generation, limit));
    }
    let max = u32::from_le_bytes(body[88..92].try_into().unwrap());
    if max == 0 {
        return Err(at(88, Fault::Maximum).values(max, 1u32));
    }
    if generation < key.generation {
        return Ok(None);
    }
    if body[32..64] != key.digest {
        return Err(at(32, Fault::Digest));
    }
    if max != key.max {
        return Err(at(88, Fault::Maximum).values(max, key.max));
    }
    let sequence = u64::from_le_bytes(body[64..72].try_into().unwrap());
    let frames = u64::from_le_bytes(body[72..80].try_into().unwrap());
    if (sequence == 0) != (frames == 0) {
        return Err(at(72, Fault::Pairing).values(frames, u64::from(sequence != 0)));
    }
    if let Some(limit) = boundary(sequence, frames, key) {
        return Err(at(72, Fault::Count).values(frames, limit));
    }
    let end = u64::from_le_bytes(body[80..88].try_into().unwrap());
    let expected = key.end(frames);
    if u128::from(end) != expected {
        return Err(at(80, Fault::End).values(end, expected));
    }
    if end > audio_len {
        return Err(at(80, Fault::End).values(end, audio_len));
    }
    let padded = expected + (expected & 1);
    if padded > u128::from(key.extent) {
        return Err(at(80, Fault::Extent).values(padded, key.extent));
    }
    Ok(Some(Record { sequence, frames, end }))
}

fn pending_end(key: Key, index: usize, ack: Ack, start: u64, frames: u32) -> Result<u128, Issue> {
    let pending = key.issue(index, 72, Fault::Pending);
    if frames == 0 || frames > key.max {
        return Err(pending.values(frames, frames.clamp(1, key.max)));
    }
    if let Ack::Exact(a) = ack
        && start != a
    {
        return Err(pending.values(start, a));
    }
    let after = u128::from(start) + u128::from(frames);
    if after > u128::from(key.frames) {
        return Err(pending.values(after, key.frames));
    }
    // The frame ceiling proves the conversion. The creation header is even.
    let end = key.end(after as u64);
    let padded = end + (end & 1);
    if padded > u128::from(key.extent) {
        return Err(pending.values(padded, key.extent));
    }
    Ok(after)
}

fn exposure(key: Key, index: usize, record: Record, previous: Option<Record>, history: History) -> Result<Exposure, Issue> {
    let count = record.frames;
    let uncertain = Exposure::Uncertain(key.max);
    let ack_error = key.issue(index, 72, Fault::Acknowledgment);
    if let Ack::Exact(a) | Ack::AtLeast(a) = history.ack
        && count < a
    {
        return Err(ack_error.values(count, a));
    }

    let Pending::Append { start, frames } = history.pending else {
        if let Ack::Exact(a) = history.ack {
            if count != a {
                return Err(ack_error.values(count, a));
            }
            if history.pending == Pending::None {
                return Ok(Exposure::Whole);
            }
        }
        return Ok(uncertain);
    };

    let pending = key.issue(index, 72, Fault::Pending);
    let after = pending_end(key, index, history.ack, start, frames)?;

    let missing = count == start;
    if !missing {
        if u128::from(count) != after {
            return Err(pending.values(count, if count < start { u128::from(start) } else { after }));
        }
        // A positive published count already implies a positive sequence.
        let prior = record.sequence.checked_sub(1).ok_or(pending)?;
        if let Some(limit) = boundary(prior, start, key) {
            return Err(pending.values(start, limit));
        }
        if let Some(old) = previous
            && old.frames != start
        {
            return Err(pending.values(old.frames, start));
        }
    }
    // For an unpublished append, sequence <= count < after <= u64::MAX
    // proves there is room for the next sequence as well.
    match history.ack {
        Ack::Exact(_) if missing => Ok(Exposure::Missing(frames)),
        Ack::Exact(_) => Ok(Exposure::Whole),
        _ => Ok(uncertain),
    }
}

/// Select from two stable slot reads under a prevalidated creation binding.
/// Audio length constrains published ends only. It supplies no history evidence.
pub(super) fn select(key: Key, audio_len: u64, slots: [Slot<'_>; 2], history: History) -> Result<Selected, Issue> {
    let first = decode(key, audio_len, 0, slots[0])?;
    let second = decode(key, audio_len, 1, slots[1])?;
    let (slot, record, previous) = match (first, second) {
        (None, None) => {
            return Err(Issue { fault: Fault::NoCurrent, slot: None, offset: None, observed: None, required: None });
        }
        (Some(a), None) => (0, a, None),
        (None, Some(b)) => (1, b, None),
        (Some(a), Some(b)) if a.sequence == b.sequence => {
            if a != b {
                return Err(key.issue(1, 72, Fault::Duplicate).values(b.frames, a.frames));
            }
            (0, a, None)
        }
        (Some(a), Some(b)) => {
            let (index, new, old) = if a.sequence > b.sequence { (0, a, b) } else { (1, b, a) };
            let next = u128::from(old.sequence) + 1;
            if u128::from(new.sequence) != next {
                return Err(key.issue(index, 64, Fault::Gap).values(new.sequence, next));
            }
            let min = u128::from(old.frames) + 1;
            let max = u128::from(old.frames) + u128::from(key.max);
            let count = u128::from(new.frames);
            if !(min..=max).contains(&count) {
                return Err(key.issue(index, 72, Fault::Increase).values(count, count.clamp(min, max)));
            }
            (index, new, Some(old))
        }
    };
    Ok(Selected { slot, record, exposure: exposure(key, slot, record, previous, history)? })
}

fn damaged_envelope(fault: Fault) -> bool {
    matches!(fault, Fault::Magic | Fault::Version | Fault::Length | Fault::Crc)
}

/// Recheck the same stable observations after strict selection refused them.
/// Only the source length is deferred during record validation. In particular,
/// a recorded end must still agree with its count and fit the creation limits.
pub(super) fn salvage(key: Key, audio_len: u64, mut slots: [Slot<'_>; 2], history: History, issue: Issue) -> Option<(Selected, Salvage)> {
    if !damaged_envelope(issue.fault) && !matches!(issue.fault, Fault::Acknowledgment | Fault::Pending | Fault::End) {
        return None;
    }
    let available = audio_len.checked_sub(key.header)?.checked_div(key.stride)?;
    let mut damaged = None;
    for (index, slot) in slots.iter_mut().enumerate() {
        if let Err(error) = decode(key, u64::MAX, index, *slot) {
            if !damaged_envelope(error.fault) || damaged.is_some() {
                return None;
            }
            damaged = Some(error);
            *slot = Slot { marker: Some(0), body: &[] };
        }
    }

    // Establish support and check pair consistency without allowing receipts
    // to extend the publication. Check pending evidence against the claim,
    // never against a possibly truncated copy.
    let mut pending_ahead = 0;
    let mut selected = match select(key, u64::MAX, slots, history) {
        Ok(selected) => selected,
        Err(error) if matches!(error.fault, Fault::Acknowledgment | Fault::Pending) => {
            let independent = History { ack: Ack::Unknown, pending: Pending::Unknown };
            let support = select(key, u64::MAX, slots, independent).ok()?;
            let delivered = match history.ack {
                Ack::Exact(a) | Ack::AtLeast(a) => a,
                Ack::Unknown => 0,
            };
            // A later pending block cannot be represented in the surviving
            // publication. Its own position and size must still be possible.
            if let Pending::Append { start, frames } = history.pending {
                if start <= support.record.frames || start < delivered {
                    return None;
                }
                pending_end(key, support.slot, history.ack, start, frames).ok()?;
                pending_ahead = start - support.record.frames;
            } else if delivered <= support.record.frames {
                return None;
            }
            support
        }
        Err(_) => return None,
    };
    let claimed_frames = selected.record.frames;
    let frames = claimed_frames.min(available);
    let short_frames = claimed_frames - frames;
    let acknowledged_loss = match history.ack {
        Ack::Exact(a) if a > frames => Some(AcknowledgedLoss::Exact(a - frames)),
        Ack::AtLeast(a) if a > frames => Some(AcknowledgedLoss::AtLeast(a - frames)),
        _ => None,
    };
    if damaged.is_none() && short_frames == 0 && pending_ahead == 0 && acknowledged_loss.is_none() {
        return None;
    }
    selected.record.frames = frames;
    selected.record.end = u64::try_from(key.end(frames)).ok()?;
    selected.exposure = Exposure::Unverified;
    Some((selected, Salvage { issue, damaged, claimed_frames, short_frames, pending_ahead, acknowledged_loss }))
}
