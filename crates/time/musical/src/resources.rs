//! Caller policy for one off-thread operation.
use super::{Change, Checked, Error, Failure, Row, Tempo, Vec, fractional::Segment, reserved};

/// Worst-case payload reservation, excluding existing maps and allocator metadata.
/// The two reservations overlap. Scratch is requested only on wide replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Estimate {
    /// Retained table reservation in bytes.
    pub rows: usize,
    /// Maximum additional temporary bytes.
    pub scratch: usize,
}

pub(super) fn slots(count: usize) -> usize {
    // Even the full tick domain in two maps needs fewer than 2^43 slots.
    // On 32-bit targets representable slices already bound count by address space.
    ((53 * count as u128 + 128).div_ceil(32)).min(usize::MAX as u128) as usize
}

fn bytes<T>(n: usize) -> Result<usize, Error> {
    n.checked_mul(size_of::<T>()).filter(|&s| s <= isize::MAX as usize).ok_or(Error::Storage)
}

impl Estimate {
    /// Scan source tags without allocating. All-MIDI maps need no wide scratch.
    /// Does not validate ordering or values.
    pub fn map(events: &[Change]) -> Result<Self, Error> {
        if events.is_empty() {
            return Err(Error::Count);
        }
        let rows = bytes::<Row>(events.len())?;
        let scratch = if events.iter().all(|e| matches!(e.tempo, Tempo::Micros(_))) { 0 } else { bytes::<[u32; 2]>(slots(events.len()))? };
        Ok(Self { rows, scratch })
    }

    /// Estimate isolated exact placement from the two start counts.
    pub fn placement(old: usize, new: usize) -> Result<Self, Error> {
        let count = old.checked_add(new).ok_or(Error::Storage)?;
        if old == 0 || new == 0 {
            return Err(Error::Count);
        }
        Ok(Self { rows: 0, scratch: bytes::<[u32; 3]>(slots(count - 2))? })
    }

    /// Estimate the bulk edit context from the two start counts.
    pub fn retime(old: usize, new: usize) -> Result<Self, Error> {
        let mut estimate = Self::placement(old, new)?;
        estimate.rows = bytes::<Segment>(old + new - 1)?;
        Ok(estimate)
    }
}

/// Charges for the most recent operation, including a failed attempt.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    /// Input, union, identity and replay rows visited.
    pub rows: u128,
    /// Wide digits scanned during exact updates and comparisons.
    pub limbs: u128,
    /// Peak successfully reserved payload bytes, including scratch.
    pub peak_bytes: usize,
}

/// Off-thread allowances and accounting. Default imposes no policy limits.
/// A visit is a row or a wide digit scan. Fixed arithmetic and the searches
/// inside each operation are not counted separately.
#[derive(Default, Debug)]
pub struct Resources {
    /// Maximum simultaneous payload reservation, in bytes.
    pub bytes: Option<usize>,
    /// Maximum combined row and wide digit visits.
    pub visits: Option<u128>,
    /// Reset automatically on entry, available even on failure.
    pub usage: Usage,
}

impl Resources {
    pub(super) fn reset(&mut self) {
        self.usage = Usage::default();
    }
    pub(super) fn charge(&mut self, rows: u128, limbs: usize) -> Checked<()> {
        let limbs = limbs as u128;
        if self.visits.is_some_and(|max| self.usage.rows + self.usage.limbs + rows + limbs > max) {
            return Err(Failure::WorkLimit);
        }
        self.usage.rows += rows;
        self.usage.limbs += limbs;
        Ok(())
    }
    // All operations retain at most one table and one concurrent scratch buffer.
    pub(super) fn reserve<T>(&mut self, n: usize) -> Checked<Vec<T>> {
        let total = self.usage.peak_bytes.checked_add(bytes::<T>(n)?).ok_or(Error::Storage)?;
        if self.bytes.is_some_and(|max| total > max) {
            return Err(Failure::ByteLimit);
        }
        let v = reserved(n)?;
        self.usage.peak_bytes = total;
        Ok(v)
    }
}
