use crate::{Key, LOCAL_LIMIT, Quality, fit};

/// Immutable calibration for one successful fit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot(pub(super) Info);

/// Descriptive copy of the calibration and its evidence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Info {
    /// Stream identity.
    pub key: Key,
    /// Successful fit number, starting at one for each estimator.
    pub revision: u64,
    /// Worst retained provenance.
    pub quality: Quality,
    /// Maximum source offset bound when all points are measured and bounded.
    pub source_uncertainty_ns: Option<u64>,
    /// Empirical fit statistic, not a physical error bound.
    pub residual_ns: f64,
    /// Fitted host nanoseconds per frame.
    pub period_ns: f64,
    /// Fitted host time at the first ordinal relative to the host origin.
    pub offset_ns: f64,
    /// Earliest covered ordinal and local frame origin.
    pub first_frame: u64,
    /// First retained host callback time.
    pub host_origin_ns: u64,
    /// First ordinal in the latest retained buffer.
    pub observed_frame: u64,
    /// Inclusive upper endpoint including projection.
    pub last_frame: u64,
    /// Latest retained host callback time.
    pub observed_at_ns: u64,
    /// Inclusive deadline for using this snapshot.
    pub valid_until_ns: u64,
    /// Period rounded to whole femtoseconds.
    pub fs_per_frame: u64,
    /// Time between first and last retained callbacks.
    pub span_ns: u64,
}

/// A converted value with the evidence used at read time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// Host nanoseconds or device frame ordinal as requested.
    pub value: u64,
    /// Calibration used for this conversion.
    pub info: Info,
    /// Elapsed host nanoseconds since the latest retained callback.
    pub age_ns: u64,
    /// The queried or returned ordinal exceeds the last observed first ordinal.
    pub projected: bool,
    /// Absolute error bound in result units. Unknown in this profile because
    /// source offset information alone cannot bound bias and drift.
    pub conversion_uncertainty: Option<u64>,
}

/// Why a map or conversion was unavailable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadError {
    /// Key does not identify this clock.
    WrongClock,
    /// Read time outside the inclusive validity interval.
    Stale,
    /// Ordinal outside the inclusive coverage interval.
    OutsideCoverage,
    /// Local arithmetic domain exceeded or result out of range.
    Arithmetic,
    /// Insufficient observations or span.
    Warmup,
    /// No map before acquisition or following invalidation or rejection.
    Absent,
}

// Compare the fractional part directly. Adding 0.5 before truncation
// would round the predecessor of 0.5 to the wrong integer.
fn add_delta(origin: u64, delta: f64) -> Result<u64, ReadError> {
    if !delta.is_finite() || delta.abs() > LOCAL_LIMIT as f64 {
        return Err(ReadError::Arithmetic);
    }
    let whole = delta as i64;
    let fraction = delta - whole as f64;
    let rounded = whole + i64::from(fraction >= 0.5) - i64::from(fraction <= -0.5);
    origin.checked_add_signed(rounded).ok_or(ReadError::Arithmetic)
}

#[test]
fn signed_ties_and_adjacent_floats() {
    let below = f64::from_bits(0.5_f64.to_bits() - 1);
    assert_eq!(add_delta(100, -0.5), Ok(99));
    assert_eq!(add_delta(100, -below), Ok(100));
    assert_eq!(add_delta(100, below), Ok(100));
    assert_eq!(add_delta(100, 0.5), Ok(101));
    assert_eq!(add_delta(0, -0.5), Err(ReadError::Arithmetic));
    assert_eq!(add_delta(u64::MAX, 0.5), Err(ReadError::Arithmetic));
    let limit = LOCAL_LIMIT as f64;
    assert_eq!(add_delta(0, limit), Ok(1 << 40));
    assert_eq!(add_delta(0, limit.next_up()), Err(ReadError::Arithmetic));
}

impl Snapshot {
    /// Inspect this map without modifying it.
    pub fn info(&self) -> Info {
        self.0
    }

    fn check(&self, key: Key, now_ns: u64) -> Result<(), ReadError> {
        if key != self.0.key {
            return Err(ReadError::WrongClock);
        }
        if !(self.0.observed_at_ns..=self.0.valid_until_ns).contains(&now_ns) {
            return Err(ReadError::Stale);
        }
        Ok(())
    }

    fn cover(&self, frame: u64) -> Result<(), ReadError> {
        if !(self.0.first_frame..=self.0.last_frame).contains(&frame) {
            return Err(ReadError::OutsideCoverage);
        }
        Ok(())
    }

    fn reading(&self, frame: u64, value: u64, now_ns: u64) -> Reading {
        Reading {
            value,
            info: self.0,
            age_ns: now_ns - self.0.observed_at_ns,
            projected: frame > self.0.observed_frame,
            conversion_uncertainty: None,
        }
    }

    /// Convert a covered ordinal to host nanoseconds at read time `now_ns`.
    pub fn frame_to_host(&self, key: Key, frame: u64, now_ns: u64) -> Result<Reading, ReadError> {
        self.check(key, now_ns)?;
        self.cover(frame)?;
        let delta = self.0.offset_ns + (frame - self.0.first_frame) as f64 * self.0.period_ns;
        let host = add_delta(self.0.host_origin_ns, delta)?;
        Ok(self.reading(frame, host, now_ns))
    }

    /// Convert an event timestamp to a frame at read time `now_ns`. Keep
    /// the original event time separately, since the result is quantized.
    pub fn host_to_frame(&self, key: Key, host_ns: u64, now_ns: u64) -> Result<Reading, ReadError> {
        self.check(key, now_ns)?;
        let host = fit::local(i128::from(host_ns) - i128::from(self.0.host_origin_ns)).map_err(|_| ReadError::Arithmetic)?;
        let frame = add_delta(self.0.first_frame, (host - self.0.offset_ns) / self.0.period_ns)?;
        self.cover(frame)?;
        Ok(self.reading(frame, frame, now_ns))
    }
}
