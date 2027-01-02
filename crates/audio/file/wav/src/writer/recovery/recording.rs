use super::records::{self, Key, Record};
use super::{Binding, Continuity, Creation, Failure, Object, Stage, Store, validate};
use crate::writer::{Cost, Hold, Limits, Planes, Sink, Size, State, Writer};

/// Serial recorder for one fresh binding. Keep both objects private, exclusive
/// and continuously available. Keep each submitted block and its frame offset
/// independently until delivery is acknowledged. Never resume after an I/O
/// failure. Quiesce the store and recover into a separate object instead.
#[must_use]
pub struct Recording<S: Store> {
    writer: Writer<Bridge<S>>,
    outstanding: bool,
}

struct Bridge<S> {
    store: S,
    key: Key,
    current: Record,
    submitting: bool,
}

impl<S: Store> Bridge<S> {
    fn slot_write(&mut self, offset: u64, bytes: &[u8]) -> Result<(), Stage> {
        if self.store.write(Object::Slots, offset, bytes) == Some(bytes.len()) { Ok(()) } else { Err(Stage::Publish) }
    }

    fn publish(&mut self, proposal: Record) -> Result<(), Stage> {
        let base = self.key.bases[(proposal.sequence & 1) as usize];
        self.slot_write(base, &records::encode(self.key, proposal))?;
        self.slot_write(base + 96, &[0xa5])?;
        self.current = proposal;
        Ok(())
    }

    fn initialize(&mut self, original: &[u8]) -> Result<(), Failure> {
        let failed = Failure::Refused(Stage::Initialize);
        for base in self.key.bases {
            if self.store.write(Object::Slots, base, &[0; 97]) != Some(97) {
                return Err(failed);
            }
        }
        let mut header = [0; 116];
        let header = &mut header[..original.len()];
        if !super::read_full(&mut self.store, Object::Audio, 0, header) || header != original {
            return Err(failed);
        }
        for base in self.key.bases {
            let mut slot = [0; 97];
            if !super::read_full(&mut self.store, Object::Slots, base, &mut slot) || slot != [0; 97] {
                return Err(failed);
            }
        }
        self.publish(self.current).map_err(Failure::Refused)?;
        let mut slot = [0; 97];
        if !super::read_full(&mut self.store, Object::Slots, self.key.bases[0], &mut slot)
            || slot[96] != 0xa5
            || slot[..96] != records::encode(self.key, self.current)
        {
            return Err(Failure::Refused(Stage::Publish));
        }
        Ok(())
    }
}

impl<S: Store> Sink for Bridge<S> {
    type Failure = Stage;

    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, Stage> {
        // A finish pad can have the very same offset as a payload.
        if !self.submitting {
            return self.store.write(Object::Audio, offset, bytes).ok_or(Stage::Storage);
        }

        // Writer has validated and packed one nonempty block, including
        // capacity for its padded end. Each previous transaction added at
        // least one frame, so even the sequence increment fits.
        let length = bytes.len() as u64;
        let proposal = Record { sequence: self.current.sequence + 1, frames: self.current.frames + length / self.key.stride, end: offset + length };
        if self.current.sequence != 0 {
            let alternate = self.key.bases[(proposal.sequence & 1) as usize];
            self.slot_write(alternate + 96, &[0])?;
        }
        let actual = self.store.write(Object::Audio, offset, bytes).ok_or(Stage::Storage)?;
        if actual != bytes.len() {
            return Ok(actual); // Writer poisons on either short or excessive counts.
        }
        if !matches!(self.store.len(Object::Audio), Some(n) if n >= proposal.end) {
            return Err(Stage::Length);
        }
        self.publish(proposal)?;
        Ok(actual)
    }
}

impl<S: Store> Recording<S> {
    /// Initialize fresh storage and confirm sequence zero before admitting
    /// audio. Supply the exact template slice and its independently verified
    /// digest. On error retain the objects and registry for diagnosis.
    pub fn create(store: S, binding: Binding, original: &[u8], verified_digest: [u8; 32]) -> Result<Self, Failure> {
        let (key, continuity) = validate(&store, &binding, original, verified_digest)?;
        if continuity != Continuity::Established {
            return Err(Failure::Refused(Stage::Continuity));
        }
        if store.creation(&binding) != Creation::Unfinished {
            return Err(Failure::Refused(Stage::Registry));
        }
        let bridge = Bridge { store, key, current: Record { sequence: 0, frames: 0, end: key.header }, submitting: false };
        let limits = Limits { block_frames: u64::from(key.max), ..binding.limits };
        let mut writer = Writer::new(bridge, binding.format, None, limits);
        writer.opening().map_err(Failure::Write)?;
        let count = u128::from(limits.frames);
        if !writer.sink.store.reserve(4 + 3 * count, 291 + 98 * count) {
            return Err(Failure::Refused(Stage::Reserve));
        }
        writer.begin().map_err(Failure::Write)?;
        writer.sink.initialize(original)?;
        let store = &mut writer.sink.store;
        if !store.confirm_creation(&binding) || store.creation(&binding) != Creation::Complete {
            return Err(Failure::Refused(Stage::Registry));
        }
        Ok(Self { writer, outstanding: false })
    }

    /// Cumulative published frames known to this recorder, including a
    /// successful submission still awaiting acknowledgment.
    pub fn accepted(&self) -> u64 {
        self.writer.accepted()
    }

    /// Audio writer charges only. Slot writes have a separate reservation.
    pub fn cost(&self) -> Cost {
        self.writer.cost()
    }

    /// Plan one additional block, ignoring receipts, holds and sample values.
    pub fn fit(&self, additional_frames: u64) -> Result<Size, Failure> {
        self.writer.fit(additional_frames).map_err(Failure::Write)
    }

    fn ready(&self, retry: bool) -> Result<(), Failure> {
        let receipt_hold = self.writer.state == State::Active && matches!(self.writer.held, Some(Hold::Receipt));
        if self.outstanding || (!retry && receipt_hold) {
            return Err(Failure::Refused(Stage::State));
        }
        Ok(())
    }

    /// Submit one complete block with packing space for the entire payload.
    /// A nonempty success requires acknowledgment before the next submission.
    /// Audio refused while awaiting that receipt requires an explicit retry
    /// after acknowledgment, even if the block would otherwise fit.
    pub fn append(&mut self, planes: Planes<'_>, scratch: &mut [u8]) -> Result<(), Failure> {
        self.submit(None, planes, scratch)
    }

    /// Replace refused audio at the accepted frame offset. Submit any
    /// remainder of a split retry separately after acknowledging this block.
    pub fn retry_append(&mut self, frame_offset: u64, planes: Planes<'_>, scratch: &mut [u8]) -> Result<(), Failure> {
        self.submit(Some(frame_offset), planes, scratch)
    }

    fn submit(&mut self, retry: Option<u64>, planes: Planes<'_>, scratch: &mut [u8]) -> Result<(), Failure> {
        if let Err(failure) = self.ready(retry.is_some()) {
            self.writer.hold(Hold::Receipt, planes);
            return Err(failure);
        }
        let before = self.accepted();
        self.writer.sink.submitting = true;
        // Writer closes before entering the bridge, including on unwind.
        self.writer.submit(retry, planes, scratch).map_err(Failure::Write)?;
        self.outstanding = self.accepted() != before;
        Ok(())
    }

    /// Confirm delivery of exactly the outstanding cumulative frame count.
    /// A mistaken receipt leaves the outstanding state unchanged.
    pub fn acknowledge(&mut self, frames: u64) -> Result<(), Failure> {
        if !self.outstanding || frames != self.accepted() {
            return Err(Failure::Refused(Stage::State));
        }
        self.outstanding = false;
        Ok(())
    }

    /// Finalize after all receipts. Enforce the reported file length and
    /// close storage successfully before installation.
    pub fn finish(&mut self) -> Result<Size, Failure> {
        self.ready(false)?;
        self.writer.sink.submitting = false;
        self.writer.finish().map_err(Failure::Write)
    }

    /// Return the adapter without closing, installing or removing evidence.
    pub fn into_inner(self) -> S {
        self.writer.into_inner().store
    }
}
