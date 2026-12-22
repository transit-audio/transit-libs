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
    /// Optional off-thread preflight. Scan through the first non-MIDI tag,
    /// at most n row visits, no allocation. Poll before each tag. Counts
    /// exclude polls and fixed work. Report cancellation, work refusal,
    /// empty input or size overflow without a partial estimate. Ordering
    /// and tempo values are validated only during preparation.
    pub fn map(events: &[Change], limits: Limits, mut stop: Stop<'_>) -> Report<Self> {
        Resources::run(limits, |resources| {
            if events.is_empty() {
                return Err(Error::Count.into());
            }
            let rows = bytes::<Row>(events.len())?;
            for e in events {
                stop.poll()?;
                resources.charge(1, 0)?;
                if !matches!(e.tempo, Tempo::Micros(_)) {
                    return Ok(Self { rows, scratch: bytes::<[u32; 2]>(slots(events.len()))? });
                }
            }
            Ok(Self { rows, scratch: 0 })
        })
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

/// Charges for one operation, including a failed attempt.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    /// Input, union, identity and replay rows visited.
    pub rows: u128,
    /// Wide digits scanned during exact updates and comparisons.
    pub limbs: u128,
    /// Peak successfully reserved payload bytes, including scratch.
    pub peak_bytes: usize,
    /// Payload held by the returned table. Zero on refusal or scalar output.
    pub retained_bytes: usize,
}

/// A caller must explicitly allow unbounded consumption on each axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit<T> {
    /// Inclusive ceiling. Zero permits only uncharged operations.
    AtMost(T),
    /// No policy ceiling. Storage and arithmetic can still fail.
    Unlimited,
}

/// Per-operation allowances. A visit is one processed row or scanned
/// wide digit. Zero visits still permits fixed work and table searches.
///
/// ```compile_fail
/// use transit_time_musical::Limits;
/// let _: Limits = Default::default();
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Concurrent heap payload requested by this call.
    pub bytes: Limit<usize>,
    /// Sum of row and wide digit visits in this call.
    pub visits: Limit<u128>,
}

/// Required cooperative cancellation choice. A poll may wait for an
/// allocation or a full limb scan. No elapsed-time guarantee.
pub enum Stop<'a> {
    /// Always continue within the supplied limits.
    Never,
    /// Stop if the callback returns true.
    Poll(&'a mut dyn FnMut() -> bool),
}
impl Stop<'_> {
    pub(super) fn poll(&mut self) -> Checked<()> {
        if let Self::Poll(check) = self
            && check()
        {
            return Err(Failure::Cancelled);
        }
        Ok(())
    }
}

/// A complete result or a distinct refusal, together with actual charges.
#[must_use]
#[derive(Debug)]
pub struct Report<T> {
    /// No partial value or approximate fallback on failure.
    pub result: Result<T, Failure>,
    /// Includes work completed before refusal. A denied charge is excluded.
    pub usage: Usage,
}

pub(super) struct Resources {
    limits: Limits,
    usage: Usage,
}

impl Resources {
    pub(super) fn run<T>(limits: Limits, work: impl FnOnce(&mut Self) -> Checked<T>) -> Report<T> {
        let (result, usage) = Self::attempt(limits, work);
        Report { result, usage }
    }

    // Preserve operation-specific diagnostics while sharing refusal accounting.
    pub(super) fn attempt<T, E>(limits: Limits, work: impl FnOnce(&mut Self) -> Result<T, E>) -> (Result<T, E>, Usage) {
        let mut resources = Self { limits, usage: Usage::default() };
        let result = work(&mut resources);
        let mut usage = resources.usage;
        if result.is_err() {
            usage.retained_bytes = 0;
        }
        (result, usage)
    }
    pub(super) fn table<T>(&mut self, n: usize) -> Checked<Vec<T>> {
        let rows = self.reserve(n)?;
        self.usage.retained_bytes = self.usage.peak_bytes;
        Ok(rows)
    }
    pub(super) fn charge(&mut self, rows: u128, limbs: usize) -> Checked<()> {
        let limbs = limbs as u128;
        if matches!(self.limits.visits, Limit::AtMost(max) if self.usage.rows + self.usage.limbs + rows + limbs > max) {
            return Err(Failure::WorkLimit);
        }
        self.usage.rows += rows;
        self.usage.limbs += limbs;
        Ok(())
    }
    // All operations retain at most one table and one concurrent scratch buffer.
    pub(super) fn reserve<T>(&mut self, n: usize) -> Checked<Vec<T>> {
        let total = self.usage.peak_bytes.checked_add(bytes::<T>(n)?).ok_or(Error::Storage)?;
        if matches!(self.limits.bytes, Limit::AtMost(max) if total > max) {
            return Err(Failure::ByteLimit);
        }
        let v = reserved(n)?;
        self.usage.peak_bytes = total;
        Ok(v)
    }
}
