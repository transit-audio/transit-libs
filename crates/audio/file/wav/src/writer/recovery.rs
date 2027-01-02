//! Process-failure recording and reconstruction under continuous, coherent
//! local storage. The adapter supplies independently retained evidence. A
//! progress CRC checks only its body. It cannot authenticate samples or
//! establish durability after a system failure.

mod recording;
mod records;

pub use recording::Recording;
pub use records::{Ack, AcknowledgedLoss, Exposure, Fault, History, Issue, Pending, Salvage};

use super::{Error, Format, Limits, Sink, Writer};
use records::{Key, Slot};

/// Distinct objects under the adapter's control.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Object {
    /// Original WAVE, possibly preallocated or partially closed.
    Audio,
    /// Two fixed progress regions.
    Slots,
    /// Separate private reconstruction.
    Output,
}

/// Independent evidence of uninterrupted coherent storage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Continuity {
    /// Established for this take since creation.
    Established,
    /// Unproved, including after a system restart.
    Unknown,
    /// Evidence conflicts with the recovery assumptions.
    Contradicted,
}

/// Independently discoverable creation state for this take and generation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Creation {
    /// Creation verified and recorded.
    Complete,
    /// Positively known unfinished.
    Unfinished,
    /// Missing or ambiguous evidence.
    Unknown,
}

/// Immutable process-mode binding. Retain separately with the original
/// template, object identities and continuity evidence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Binding {
    /// Nonzero take identity in wire order.
    pub id: [u8; 16],
    /// Fresh nonzero epoch.
    pub generation: u64,
    /// SHA-256 of exactly the original header bytes.
    pub digest: [u8; 32],
    /// Original WAVE profile.
    pub format: Format,
    /// Audio budgets. Extent includes padding and respects every storage,
    /// profile and host ceiling.
    pub limits: Limits,
    /// Positive maximum transaction in frames, within the block ceiling.
    pub max: u32,
    /// Increasing absolute starts of two disjoint 97-byte regions.
    pub bases: [u64; 2],
}

/// Build the original zero-frame header and its exact length. Exclude
/// trailing array zeros from the saved slice and digest.
pub fn template(format: Format) -> Option<([u8; 116], usize)> {
    format.valid().then(|| (format.header(), format.header_len() as usize))
}

/// Protocol check or transfer at which progress stopped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    /// Qualified exclusive access.
    Ownership,
    /// Storage continuity.
    Continuity,
    /// Independent binding and object verification.
    Identity,
    /// Take identifier.
    Id,
    /// Creation epoch.
    Generation,
    /// Transaction bound.
    Maximum,
    /// Zero-frame profile and bytes.
    Template,
    /// Independently verified digest.
    Digest,
    /// Fixed slot placement.
    Bases,
    /// Padded extent ceiling.
    Extent,
    /// Progress write reservation.
    Reserve,
    /// Initial region writes or readback.
    Initialize,
    /// Progress mutation or publication check.
    Publish,
    /// Discoverable creation state.
    Registry,
    /// Logical object lengths.
    Length,
    /// Original audio transfer.
    Storage,
    /// Reconstruction capacity or transfer.
    Copy,
    /// Reconstructed length or byte comparison.
    Verify,
    /// Independent strict inspection.
    Inspect,
    /// Caller workspace.
    Scratch,
    /// Receipt protocol.
    State,
}

/// Preserve originals on every error, including uncertain writes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    /// A required condition failed.
    Refused(Stage),
    /// Positive evidence that creation never completed.
    Unfinished,
    /// Progress evidence or history failed validation.
    Slot(Issue),
    /// Restart reconstruction from the originals with adequate resources.
    Incomplete {
        /// Interrupted operation.
        stage: Stage,
        /// Required output length or minimum scratch size in bytes.
        required: u64,
    },
    /// Plain writer diagnostic, including terminal transfer errors.
    Write(Error<Stage>),
}

/// Synchronous adapter. Maintain exclusive access and stable evidence for
/// the entire operation. Completed writes and length changes must be visible
/// before return. An interrupted initialized byte must be old or new.
/// Never replay uncertain writes. Keep both originals immutable throughout
/// recovery. Retain pending data and receipts independently, and manage
/// verified installation and eventual retirement by take identity.
pub trait Store {
    /// Qualified storage, exclusive ownership and prior work quiescent.
    fn exclusive(&self) -> bool;
    /// Supply current evidence through this point.
    fn continuity(&self) -> Continuity;
    /// Confirm independent binding readback, template and verified distinct
    /// object identities, including the recovery destination when applicable.
    fn bound(&self, binding: &Binding) -> bool;
    /// Consult the independent creation registry.
    fn creation(&self, binding: &Binding) -> Creation;
    /// Persist the discoverable creation-complete record.
    fn confirm_creation(&mut self, binding: &Binding) -> bool;
    /// Reserve all slot writes, separate from the audio budgets.
    fn reserve(&mut self, requests: u128, bytes: u128) -> bool;
    /// Current logical length, including any preallocation.
    fn len(&self, object: Object) -> Option<u64>;
    /// Return a positive contiguous prefix or indicate failure.
    fn read(&mut self, object: Object, offset: u64, bytes: &mut [u8]) -> Option<usize>;
    /// Complete one positioned write. Only the exact count means success.
    fn write(&mut self, object: Object, offset: u64, bytes: &[u8]) -> Option<usize>;
    /// Available padded extent in the separate destination.
    fn output_capacity(&self) -> u64;
    /// Set the exact destination length.
    fn set_output_len(&mut self, bytes: u64) -> bool;
    /// Independently inspect the destination strictly and check profile and count.
    fn inspected(&mut self, format: Format, frames: u64) -> bool;
}

/// Reconstruction evidence at return, conditional on the adapter contract.
/// With unknown continuity all audio remains unverified and exposure is
/// conditional. Recheck continuity through installation. This descriptive
/// report cannot serve as an authorization token.
#[must_use]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Report {
    /// Selected slot index.
    pub record_slot: usize,
    /// Selected publication sequence.
    pub sequence: u64,
    /// Reconstructed frames.
    pub frames: u64,
    /// Exclusive unpadded audio end.
    pub end: u64,
    /// Original logical length.
    pub source_len: u64,
    /// Unproved bytes after the reconstructed end.
    pub suffix_bytes: u64,
    /// Whole strides in the unproved suffix, possibly preallocation.
    pub suffix_frames: u64,
    /// Remaining unproved bytes after whole strides.
    pub remainder: u64,
    /// Exact padded destination length compared byte for byte.
    pub verified_len: u64,
    /// Independent receipt and pending evidence supplied by the caller.
    pub history: History,
    /// Missing-frame bounds under the continuity assumption.
    pub exposure: Exposure,
    /// Present only for an unverified prefix after strict selection failed.
    /// Never install such a copy automatically, even with established continuity.
    pub salvage: Option<Salvage>,
    /// Weakest continuity evidence observed.
    pub continuity: Continuity,
    /// True only with established continuity and all checks passing.
    pub certified: bool,
}

fn evidence(store: &impl Store, binding: &Binding) -> Result<Continuity, Failure> {
    if !store.exclusive() {
        return Err(Failure::Refused(Stage::Ownership));
    }
    let continuity = store.continuity();
    if continuity == Continuity::Contradicted {
        return Err(Failure::Refused(Stage::Continuity));
    }
    if !store.bound(binding) {
        return Err(Failure::Refused(Stage::Identity));
    }
    Ok(continuity)
}

fn validate(store: &impl Store, binding: &Binding, original: &[u8], verified_digest: [u8; 32]) -> Result<(Key, Continuity), Failure> {
    let continuity = evidence(store, binding)?;
    let Binding { id, generation, digest, format, limits, max, bases } = *binding;
    if id == [0; 16] {
        return Err(Failure::Refused(Stage::Id));
    }
    if generation == 0 {
        return Err(Failure::Refused(Stage::Generation));
    }
    if max == 0 || u64::from(max) > limits.block_frames {
        return Err(Failure::Refused(Stage::Maximum));
    }
    let (bytes, h) = template(format).ok_or(Failure::Refused(Stage::Template))?;
    if original != &bytes[..h] {
        return Err(Failure::Refused(Stage::Template));
    }
    if verified_digest != digest {
        return Err(Failure::Refused(Stage::Digest));
    }
    if bases[0].checked_add(97).is_none_or(|end| end > bases[1]) || bases[1].checked_add(97).is_none() {
        return Err(Failure::Refused(Stage::Bases));
    }
    if limits.extent < h as u64 {
        return Err(Failure::Refused(Stage::Extent));
    }
    let key = Key {
        id,
        generation,
        digest,
        max,
        bases,
        header: h as u64,
        stride: u64::from(format.stride()),
        frames: limits.frames,
        extent: limits.extent,
    };
    Ok((key, continuity))
}

// Every requested range lies within a previously checked exclusive end.
fn prefix(store: &mut impl Store, object: Object, offset: u64, bytes: &mut [u8]) -> usize {
    let mut done = 0;
    while done < bytes.len() {
        match store.read(object, offset + done as u64, &mut bytes[done..]) {
            Some(n) if n > 0 && n <= bytes.len() - done => done += n,
            _ => break,
        }
    }
    done
}

fn read_full(store: &mut impl Store, object: Object, offset: u64, bytes: &mut [u8]) -> bool {
    prefix(store, object, offset, bytes) == bytes.len()
}

fn lengths(store: &impl Store, key: Key) -> Result<u64, Failure> {
    let length = |object| store.len(object).ok_or(Failure::Refused(Stage::Length));
    let audio = length(Object::Audio)?;
    let slots = length(Object::Slots)?;
    for (index, base) in key.bases.into_iter().enumerate() {
        if slots < base + 97 {
            let present = slots.saturating_sub(base);
            let marker = present == 96;
            return Err(Failure::Slot(Issue {
                fault: if marker { Fault::Marker } else { Fault::Body },
                slot: Some(index),
                offset: Some(base + present),
                observed: (!marker).then_some(u128::from(present)),
                required: (!marker).then_some(96),
            }));
        }
    }
    Ok(audio)
}

fn read_slot<'a>(store: &mut impl Store, base: u64, body: &'a mut [u8; 96]) -> Slot<'a> {
    let mut byte = [0];
    let marker = read_full(store, Object::Slots, base + 96, &mut byte).then_some(byte[0]);
    let received = if marker == Some(0xa5) { prefix(store, Object::Slots, base, body) } else { 0 };
    Slot { marker, body: &body[..received] }
}

// Replay plain close in memory. An odd pad lies outside the header and
// is written and verified separately when reconstructing the output.
struct Header([u8; 116], u64);

impl Sink for Header {
    type Failure = Stage;

    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, Stage> {
        if offset < self.1 {
            let start = offset as usize;
            self.0[start..start + bytes.len()].copy_from_slice(bytes);
        }
        Ok(bytes.len())
    }
}

fn output_write(store: &mut impl Store, offset: u64, bytes: &[u8], required: u64) -> Result<(), Failure> {
    if store.write(Object::Output, offset, bytes) != Some(bytes.len()) {
        return Err(Failure::Incomplete { stage: Stage::Copy, required });
    }
    Ok(())
}

fn compare(store: &mut impl Store, offset: u64, expected: &[u8], scratch: &mut [u8], required: u64) -> Result<(), Failure> {
    let scratch = &mut scratch[..expected.len()];
    if !read_full(store, Object::Output, offset, scratch) {
        return Err(Failure::Incomplete { stage: Stage::Verify, required });
    }
    if scratch != expected {
        return Err(Failure::Refused(Stage::Verify));
    }
    Ok(())
}

fn reconstruct(store: &mut impl Store, header: &[u8], end: u64, required: u64, scratch: &mut [u8]) -> Result<(), Failure> {
    let incomplete = |stage| Failure::Incomplete { stage, required };
    if store.output_capacity() < required {
        return Err(incomplete(Stage::Copy));
    }
    let chunk = (scratch.len() / 2).min(65536);
    if chunk == 0 {
        return Err(Failure::Incomplete { stage: Stage::Scratch, required: 2 });
    }
    let (source, output) = scratch.split_at_mut(chunk);
    let mut fixed = [0; 116];
    output_write(store, 0, header, required)?;
    for verifying in [false, true] {
        if verifying {
            if !store.set_output_len(required) {
                return Err(incomplete(Stage::Copy));
            }
            let len = store.len(Object::Output).ok_or_else(|| incomplete(Stage::Verify))?;
            if len != required {
                return Err(Failure::Refused(Stage::Verify));
            }
            compare(store, 0, header, &mut fixed, required)?;
        }
        let mut offset = header.len() as u64;
        while offset < end {
            let count = (end - offset).min(chunk as u64) as usize;
            let data = &mut source[..count];
            if !read_full(store, Object::Audio, offset, data) {
                return Err(Failure::Refused(Stage::Storage));
            }
            if verifying {
                compare(store, offset, data, output, required)?;
            } else {
                output_write(store, offset, data, required)?;
            }
            offset += count as u64;
        }
        if required > end {
            if verifying {
                compare(store, end, &[0], &mut fixed, required)?;
            } else {
                output_write(store, end, &[0], required)?;
            }
        }
    }
    Ok(())
}

/// Reconstruct a separate file using only the verified binding, selected
/// publication and original payload. Supply at least two scratch bytes.
/// Retry incomplete work from the beginning against unchanged sources.
/// Unknown continuity permits reconstruction only, never automatic replacement.
/// Check the report for salvage and acknowledged loss before using the copy.
pub fn recover(
    store: &mut impl Store,
    binding: Binding,
    original: &[u8],
    verified_digest: [u8; 32],
    history: History,
    scratch: &mut [u8],
) -> Result<Report, Failure> {
    let (key, initial) = validate(store, &binding, original, verified_digest)?;
    match store.creation(&binding) {
        Creation::Complete => {}
        Creation::Unfinished => return Err(Failure::Unfinished),
        Creation::Unknown => return Err(Failure::Refused(Stage::Registry)),
    }
    let source_len = lengths(store, key)?;
    let mut first = [0; 96];
    let mut second = [0; 96];
    let slots = [read_slot(store, key.bases[0], &mut first), read_slot(store, key.bases[1], &mut second)];
    let (selected, salvage) = match records::select(key, source_len, slots, history) {
        Ok(selected) => (selected, None),
        Err(issue) => {
            let (selected, evidence) = records::salvage(key, source_len, slots, history, issue).ok_or(Failure::Slot(issue))?;
            (selected, Some(evidence))
        }
    };
    let records::Record { sequence, frames, end } = selected.record;
    let header = Header(binding.format.header(), key.header);
    let mut patches = Writer::new(header, binding.format, None, binding.limits);
    patches.frames = frames;
    let size = patches.close().map_err(Failure::Write)?;
    let bytes = patches.into_inner().0;
    reconstruct(store, &bytes[..original.len()], end, size.bytes, scratch)?;
    if !store.inspected(binding.format, frames) {
        return Err(Failure::Refused(Stage::Inspect));
    }
    let final_status = evidence(store, &binding)?;
    let continuity = if initial == Continuity::Unknown { initial } else { final_status };
    let suffix_bytes = source_len - end;
    Ok(Report {
        record_slot: selected.slot,
        sequence,
        frames,
        end,
        source_len,
        suffix_bytes,
        suffix_frames: suffix_bytes / key.stride,
        remainder: suffix_bytes % key.stride,
        verified_len: size.bytes,
        history,
        exposure: selected.exposure,
        continuity,
        salvage,
        certified: salvage.is_none() && continuity == Continuity::Established,
    })
}
