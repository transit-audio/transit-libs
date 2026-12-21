//! Local measurement of a device stream against a caller's monotonic clock.
//!
//! Feed observations to an [Estimator] off the callback. Publish [Snapshot]s
//! separately and fence them at stream breaks, even within the same [Key].
//! Neither timestamps nor residual statistics establish physical accuracy.
#![no_std]
#![forbid(unsafe_code)]

mod fit;
mod read;
pub use read::{Info, ReadError, Reading, Snapshot};

/// Inclusive maximum age of a published map in host nanoseconds.
pub const HORIZON_NS: u64 = 100_000_000;
const CAPACITY: usize = 64;
const STEP_POINTS: usize = 4;
const MIN_SPACING_NS: u64 = 4_000_000;
const BACKSTEP_NS: i128 = 2_000_000;
const LOCAL_LIMIT: i128 = 1 << 40;

/// Which end of the audio path produced a timestamp.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    /// Capture precedes or coincides with the callback.
    Input,
    /// Playback follows or coincides with the callback.
    Output,
}

/// Caller-assigned identity for one fit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Key {
    /// Caller generation for this stream lifetime.
    pub generation: u64,
    /// Distinguishes clock domains within a generation.
    pub domain: u64,
    /// Fit the two directions independently.
    pub direction: Direction,
}

/// Timestamp provenance in increasing order of quality.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Quality {
    /// No usable timestamp.
    Invalid,
    /// Based on arrival time.
    Arrival,
    /// Estimated by the backend.
    BackendEstimate,
    /// Measured at source.
    Measured,
}

/// One callback and the first frame of its buffer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Observation {
    /// Stream identity.
    pub key: Key,
    /// Device ordinal.
    pub first_frame: u64,
    /// Nonzero number of frames in this buffer.
    pub frames: u32,
    /// Nominal device rate, 8,000 through 768,000 Hz.
    pub nominal_hz: u32,
    /// Monotonic host timestamp of the callback.
    pub host_ns: u64,
    /// Callback time on the backend clock.
    pub backend_callback_ns: i64,
    /// Time of the first frame on that same clock.
    pub backend_frame_ns: i64,
    /// Provenance of this observation.
    pub quality: Quality,
    /// Source offset bound, if known. Zero is a known bound.
    pub source_uncertainty_ns: Option<u64>,
    /// Declares an acquisition break only with [Quality::Invalid].
    pub discontinuity: bool,
}

impl Observation {
    fn end(self) -> Option<u64> {
        self.first_frame.checked_add(u64::from(self.frames))
    }

    fn valid(self) -> bool {
        self.frames != 0
            && self.end().is_some()
            && (8_000..=768_000).contains(&self.nominal_hz)
            && self.quality != Quality::Invalid
            && match self.key.direction {
                Direction::Input => self.backend_frame_ns <= self.backend_callback_ns,
                Direction::Output => self.backend_frame_ns >= self.backend_callback_ns,
            }
    }

    fn breaks_stream(self, previous: Self) -> bool {
        let tolerance = if previous.quality == Quality::BackendEstimate && self.quality == Quality::BackendEstimate { BACKSTEP_NS } else { 0 };
        self.host_ns <= previous.host_ns
            || self.nominal_hz != previous.nominal_hz
            || i128::from(previous.backend_callback_ns) - i128::from(self.backend_callback_ns) > tolerance
            || i128::from(previous.backend_frame_ns) - i128::from(self.backend_frame_ns) > tolerance
    }
}

/// Result of processing one observation. Check map availability separately.
/// After step recovery this describes the retry. See [Counts::discontinuities].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Update {
    /// Different key, ignored.
    Foreign,
    /// Malformed observation, history cleared.
    Invalid,
    /// Explicit break, counted as invalid and history cleared.
    AcquisitionBreak,
    /// Overlapping or regressing ordinal, ignored.
    Reordered,
    /// Timing or rate break, history cleared.
    Discontinuity,
    /// Need more points or host span.
    Warmup,
    /// A new revision is available.
    Fitted,
    /// No usable map. History retained.
    Rejected(FitError),
}

/// Failure of the final fit attempt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FitError {
    /// Coordinate outside the local domain or endpoint overflow.
    Arithmetic,
    /// An independent coordinate has no variation.
    ZeroSpread,
    /// Nonpositive or nonfinite slope.
    InvalidSlope,
    /// Rate outside the compatibility interval.
    Rate,
    /// Excessive residual.
    Residual,
    /// No representable next revision.
    RevisionOverflow,
}

/// Saturating diagnostics over the lifetime of an estimator.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Counts {
    /// Ignored foreign observations.
    pub foreign: u64,
    /// Invalid observations including acquisition breaks.
    pub invalid: u64,
    /// Ignored overlapping or regressing observations.
    pub reordered: u64,
    /// Stream breaks including steps detected during fitting.
    pub discontinuities: u64,
    /// Final failed fits excluding warmup.
    pub rejected: u64,
    /// Successful fits.
    pub fitted: u64,
}

impl Counts {
    /// Invalid observations plus detected discontinuities.
    pub fn invalidations(self) -> u64 {
        self.invalid.saturating_add(self.discontinuities)
    }
}

/// Fixed history of at most 64 observations. Update off the callback.
pub struct Estimator {
    key: Key,
    points: [Observation; CAPACITY],
    len: usize,
    counts: Counts,
    map: Result<Snapshot, ReadError>,
}

impl Estimator {
    /// Start with empty history and no map.
    pub const fn new(key: Key) -> Self {
        let unused = Observation {
            key,
            first_frame: 0,
            frames: 0,
            nominal_hz: 0,
            host_ns: 0,
            backend_callback_ns: 0,
            backend_frame_ns: 0,
            quality: Quality::Invalid,
            source_uncertainty_ns: None,
            discontinuity: false,
        };
        Self {
            key,
            points: [unused; CAPACITY],
            len: 0,
            counts: Counts { foreign: 0, invalid: 0, reordered: 0, discontinuities: 0, rejected: 0, fitted: 0 },
            map: Err(ReadError::Absent),
        }
    }

    /// Current map or the reason no map is available.
    pub fn snapshot(&self) -> Result<Snapshot, ReadError> {
        self.map
    }

    /// Diagnostics including breaks detected during step recovery.
    pub fn counts(&self) -> Counts {
        self.counts
    }

    /// Number of retained observations.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the history is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn clear(&mut self) {
        self.len = 0;
        self.map = Err(ReadError::Absent);
    }

    /// Validate, thin and fit in observation order.
    pub fn update(&mut self, point: Observation) -> Update {
        if point.key != self.key {
            self.counts.foreign = self.counts.foreign.saturating_add(1);
            return Update::Foreign;
        }
        if !point.valid() {
            self.counts.invalid = self.counts.invalid.saturating_add(1);
            self.clear();
            return if point.quality == Quality::Invalid && point.discontinuity { Update::AcquisitionBreak } else { Update::Invalid };
        }
        if let Some(previous) = self.points[..self.len].last().copied() {
            if previous.end().is_some_and(|end| point.first_frame < end) {
                self.counts.reordered = self.counts.reordered.saturating_add(1);
                return Update::Reordered;
            }
            if point.breaks_stream(previous) {
                self.counts.discontinuities = self.counts.discontinuities.saturating_add(1);
                self.clear();
                return Update::Discontinuity;
            }
            if self.len >= 2 && previous.host_ns - self.points[self.len - 2].host_ns < MIN_SPACING_NS {
                self.len -= 1;
            }
        }
        if self.len == CAPACITY {
            self.points.copy_within(1..CAPACITY, 0);
            self.len -= 1;
        }
        self.points[self.len] = point;
        self.len += 1;
        self.refit()
    }

    fn refit(&mut self) -> Update {
        let mut result = self.try_map();
        // A consistent tail cannot establish a step after a range failure.
        let probe = match result {
            Err(FitError::ZeroSpread | FitError::InvalidSlope | FitError::Rate | FitError::Residual) => true,
            Err(FitError::Arithmetic | FitError::RevisionOverflow) | Ok(_) => false,
        };
        if probe && self.len >= STEP_POINTS {
            let start = self.len - STEP_POINTS;
            if fit::model(&self.points[start..self.len], fit::Mode::Step).is_ok() {
                self.counts.discontinuities = self.counts.discontinuities.saturating_add(1);
                self.map = Err(ReadError::Absent);
                self.points.copy_within(start..self.len, 0);
                self.len = STEP_POINTS;
                result = self.try_map();
            }
        }
        match result {
            Ok(None) => {
                if self.map.is_err() {
                    self.map = Err(ReadError::Warmup);
                }
                Update::Warmup
            }
            Ok(Some(map)) => {
                self.counts.fitted = map.info().revision;
                self.map = Ok(map);
                Update::Fitted
            }
            Err(error) => {
                self.counts.rejected = self.counts.rejected.saturating_add(1);
                self.map = Err(ReadError::Absent);
                Update::Rejected(error)
            }
        }
    }

    fn try_map(&self) -> Result<Option<Snapshot>, FitError> {
        let points = &self.points[..self.len];
        if self.len < 3 || points[self.len - 1].host_ns - points[0].host_ns < 100_000_000 {
            return Ok(None);
        }
        let revision = self.counts.fitted.checked_add(1).ok_or(FitError::RevisionOverflow)?;
        fit::snapshot(points, revision).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhausted_revision_never_wraps_or_triggers_step_recovery() {
        let key = Key { generation: 1, domain: 2, direction: Direction::Output };
        let mut clock = Estimator::new(key);
        clock.counts.fitted = u64::MAX - 1;
        clock.counts.rejected = u64::MAX;
        let mut point = Observation {
            key,
            first_frame: 0,
            frames: 400,
            nominal_hz: 8_000,
            host_ns: 0,
            backend_callback_ns: 0,
            backend_frame_ns: 0,
            quality: Quality::Measured,
            source_uncertainty_ns: None,
            discontinuity: false,
        };
        for expected in [Update::Warmup, Update::Warmup, Update::Fitted, Update::Rejected(FitError::RevisionOverflow)] {
            assert_eq!(clock.update(point), expected);
            point.first_frame += 400;
            point.host_ns += 50_000_000;
            point.backend_callback_ns += 50_000_000;
            point.backend_frame_ns += 50_000_000;
        }
        assert_eq!(clock.snapshot(), Err(ReadError::Absent));
        assert_eq!(clock.counts().fitted, u64::MAX);
        assert_eq!(clock.counts().rejected, u64::MAX);
        assert_eq!(clock.counts().invalidations(), 0);
        clock.counts.invalid = u64::MAX;
        clock.counts.discontinuities = 1;
        assert_eq!(clock.counts().invalidations(), u64::MAX);
    }
}
