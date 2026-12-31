#![no_std]
#![forbid(unsafe_code)]
//! Exact signed placement and fractional continuation over prepared tempo maps.
//! Prepare and retire snapshots off the render thread. Use nearest for
//! placement and the first eligible frame for crossing a tempo boundary.
//!
//! ```rust
//! use transit_time_musical::{Change, Frame, PreparedMap, Tempo, Tick};
//! use transit_time_musical::{Limit::AtMost, Limits, Stop};
//! let limits = Limits { bytes: AtMost(4096), visits: AtMost(100) };
//! let changes = [
//!     Change { tick: Tick(0), tempo: Tempo::Binary64(159.0) },
//!     Change { tick: Tick(53), tempo: Tempo::Hundredths(12_000) },
//! ];
//! let map = PreparedMap::prepare(48_000, &changes, limits, Stop::Never).result.unwrap();
//! assert_eq!(map.frame_at(Tick(53)).unwrap().at_or_after, Frame(1000));
//! assert_eq!(map.active_change(Frame(999)).unwrap(), 0);
//! assert_eq!(map.active_change(Frame(1000)).unwrap(), 1);
//! assert_eq!(map.tick_at(Frame(1000)).unwrap().at_or_before, Tick(53));
//! ```
//!
//! Keep the result until the final decision. Prepare any bulk retime off-thread.
//! ```rust
//! use transit_time_musical::{Change,Frame,PreparedMap,Retime,Tempo,Tick};
//! use transit_time_musical::{Limit::AtMost, Limits, Stop};
//! let limits = Limits { bytes: AtMost(4096), visits: AtMost(100) };
//! let map = |b| PreparedMap::prepare(48_000,
//!     &[Change {tick:Tick(0),tempo:Tempo::Binary64(b)}], limits, Stop::Never).result.unwrap();
//! let old=map(135.0);
//! let end=old.frame_at_pulse(9.0/128.0).unwrap();
//! assert_eq!(end.nearest(),Frame(63));
//! assert_eq!(end.as_f64(),62.5);
//! let start=old.fractional_frame(0.0).unwrap();
//! assert_eq!(end.difference(start),62.5);
//! let tick=old.fractional_tick(62.5).unwrap();
//! assert_eq!(tick.as_pulses(),9.0/128.0);
//! assert_eq!(tick.nearest(),Tick(3));
//! let new=map(120.0);
//! assert_eq!(old.reanchor(&new,Frame(62),0.5).unwrap().as_f64(),70.3125);
//! let edit=Retime::prepare(&old,&new,limits,Stop::Never).result.unwrap();
//! assert_eq!(edit.place(Frame(60)).unwrap(),Frame(68));
//! assert_eq!(old.place_in(&new,Frame(60),limits,Stop::Never).result.unwrap(),Frame(68));
//! ```

extern crate alloc;
use alloc::vec::Vec;

/// Signed position in units of 1/960 quarter note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tick(pub i64);
/// Signed position in sample frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Frame(pub i64);

/// First grid code reaching the original sample on this map revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleThreshold {
    pub sample: Frame,
    /// Signed units of 2^-70 tick.
    pub code: i128,
    /// True exactly when the sample falls on the grid.
    pub exact: bool,
}

impl PreparedMap {
    /// Preserve the sample and map revision when preparing an event index.
    pub fn sample_threshold(&self, sample: Frame) -> Res<SampleThreshold> {
        if sample.0.unsigned_abs() > LIMIT as u64 {
            return Err(Error::Range);
        }
        let v = self.inverse(i128::from(sample.0) * G)?;
        Ok(SampleThreshold { sample, code: v.base + i128::from(v.rem != 0), exact: v.rem == 0 })
    }

    /// Project an exact code in units of 2^-70 tick to whole frames.
    ///
    /// ```
    /// use transit_time_musical::{Change, Frame, Limit::AtMost, Limits, PreparedMap, Stop, Tempo, Tick};
    /// let limits = Limits { bytes: AtMost(4096), visits: AtMost(100) };
    /// let events = [Change { tick: Tick(0), tempo: Tempo::Hundredths(12000) }];
    /// let map = PreparedMap::prepare(48000, &events, limits, Stop::Never).result.unwrap();
    /// let threshold = map.sample_threshold(Frame(1)).unwrap();
    /// assert!(!threshold.exact);
    /// assert_eq!(map.frame_at_code(threshold.code - 1).unwrap().at_or_before, Frame(0));
    /// assert_eq!(map.frame_at_code(threshold.code).unwrap().at_or_before, Frame(1));
    /// ```
    pub fn frame_at_code(&self, code: i128) -> Res<Projection<Frame>> {
        let v = self.at(code)?;
        fractional::integer(v.code(), 2 * G, LIMIT, Frame)
    }
}

/// Input representation is significant, even when formatted tempos match.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tempo {
    /// Authored hundredths of a quarter note per minute.
    Hundredths(u32),
    /// Microseconds per quarter note (MIDI period).
    Micros(u32),
    /// Exact stored BPM, including untagged legacy sessions.
    Binary64(f64),
}
/// The rate from this tick up to the next change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    /// Absolute start.
    pub tick: Tick,
    /// Source tempo, in the inclusive range 5 to 1000 BPM.
    pub tempo: Tempo,
}
/// Preparation or conversion failed without saturation.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Error {
    /// Sample rate outside 8,000 to 768,000 Hz.
    Rate,
    /// Nonfinite or unsupported tempo.
    Tempo,
    /// Missing origin or starts out of strict ascending order.
    Order,
    /// Input or exact result outside the position limits.
    Range,
    /// Empty map.
    Count,
    /// Could not reserve the table or scratch space.
    Storage,
}
/// Three projections of the same exact absolute position.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Projection<T> {
    /// Greatest integer no later than this position.
    pub at_or_before: T,
    /// First integer eligible for this position.
    pub at_or_after: T,
    /// Placement with exact halves away from zero.
    pub nearest: T,
}
/// Immutable snapshot. Prepare and destroy outside the audio callback.
#[derive(Debug)]
pub struct PreparedMap {
    rows: Vec<Row>,
    hz: u32,
}
const LIMIT: i64 = 1 << 40;

mod exact;
mod fractional;
pub mod meter;
pub use exact::Retime;
use fractional::{F, G};
pub use fractional::{LiveFrame, Position};
mod resources;
use resources::Resources;
pub use resources::{Estimate, Limit, Limits, Report, Stop, Usage};

/// Extended preparation, conversion and off-thread placement failures.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Original input, output or storage error.
    Map(Error),
    /// The two revisions use different sample rates.
    RateMismatch,
    /// The live estimate cannot certify the output is within range.
    UncertainRange,
    /// Caller requested abandonment. No partial result is returned.
    Cancelled,
    /// The next reservation exceeds the caller byte allowance.
    ByteLimit,
    /// The next scan exceeds the caller visit allowance.
    WorkLimit,
}
impl From<Error> for Failure {
    fn from(value: Error) -> Self {
        Self::Map(value)
    }
}
type Checked<T> = Result<T, Failure>;

#[derive(Debug, PartialEq)]
struct Row {
    p: i128,
    phase: i128,
    due: i128,
    q: i64,
    tick: i64,
}
impl Row {
    // Project the same signed phase onto whole-unit half thresholds.
    // Split at the radix point before multiplying to keep the product in i128.
    fn origin(&self) -> i128 {
        let m = 4 * i128::from(self.q);
        let low = (self.due & (G - 1)) * m + self.phase;
        (self.due >> 70) * m + 2 * (low >> 71) + i128::from(low & (2 * G - 1) != 0)
    }
}
// Produce 70 additional bits before the same 96-bit lower bound.
fn duration(row: &Row, end: i64) -> (u128, u128, u64) {
    let n = (end - row.tick) as u128 * row.p as u128;
    let q = row.q as u128;
    let h = (n % q) << 70;
    let a = (h % q) << 48;
    let b = (a % q) << 48;
    (((n / q) << 70) | (h / q), ((a / q) << 48) + (b / q), (b % q) as u64)
}

const U: u128 = 1 << 96;
const MASK: u128 = U - 1;

type Res<T> = Result<T, Error>;
fn ratio(hz: u32, src: Tempo) -> Res<(u128, u64)> {
    let (num, den) = match src {
        Tempo::Hundredths(h) => (h as u128, 100),
        Tempo::Micros(us) => (60_000_000, us as u128),
        Tempo::Binary64(b) if (5.0..=1000.0).contains(&b) => {
            let bits = b.to_bits();
            (((bits & ((1 << 52) - 1)) | (1 << 52)) as u128, 1u128 << (1075 - (bits >> 52)))
        }
        _ => return Err(Error::Tempo),
    };
    if den == 0 || num < 5 * den || num > 1000 * den {
        return Err(Error::Tempo);
    }
    let p = hz as u128 * den;
    let q = 16 * num;
    let common = gcd(p, q);
    Ok((p / common, (q / common) as u64))
}

// Preparation only. Binary64 tempos can produce numerators wider than
// u64 even after reduction. Switch widths only once both operands fit.
fn gcd(mut a: u128, mut b: u128) -> u128 {
    while (a | b) > u128::from(u64::MAX) {
        if b == 0 {
            return a;
        }
        (a, b) = (b, a % b);
    }
    let (mut x, mut y) = (a as u64, b as u64);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    u128::from(x)
}

fn reserved<T>(n: usize) -> Res<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).map_err(|_| Error::Storage)?;
    Ok(v)
}
// Exact sum A/D of the omitted residuals. Replay only through the
// latest ambiguous start, at most once per duration. Limb order is low first.
#[derive(Default)]
struct Residual {
    limbs: Vec<(u32, u32)>,
    through: usize,
}
impl Residual {
    fn advance(&mut self, rows: &[Row], end: i64, count: usize, resources: &mut Resources, stop: &mut Stop<'_>) -> Checked<()> {
        if self.limbs.is_empty() {
            self.limbs = resources.reserve(resources::slots(count))?;
            self.limbs.push((0, 1));
        }
        for i in self.through..rows.len() {
            stop.poll()?;
            resources.charge(1, 0)?;
            let row = &rows[i];
            let next = rows.get(i + 1).map_or(end, |r| r.tick);
            let (_, _, r) = duration(row, next);
            if r == 0 {
                continue;
            }
            let (mut a, mut d) = (0u128, 0u128);

            resources.charge(0, self.limbs.len())?;
            for (x, y) in &mut self.limbs {
                a += *x as u128 * row.q as u128 + *y as u128 * r as u128;
                d += *y as u128 * row.q as u128;
                (*x, *y) = (a as u32, d as u32);
                a >>= 32;
                d >>= 32;
            }
            while a != 0 || d != 0 {
                if self.limbs.len() == self.limbs.capacity() {
                    return Err(Error::Storage.into());
                }
                self.limbs.push((a as u32, d as u32));
                a >>= 32;
                d >>= 32;
            }
        }
        self.through = rows.len();
        Ok(())
    }
    // Compare m*A with gap*D using signed carries, without temporary vectors.
    fn compare(&self, m: u128, gap: u128) -> i128 {
        let mut carry = 0i128;
        let mut nonzero = false;
        for &(a, d) in &self.limbs {
            carry += a as i128 * m as i128 - d as i128 * gap as i128;
            nonzero |= carry as u32 != 0;
            carry >>= 32;
        }
        if carry < 0 {
            -1
        } else if carry > 0 || nonzero {
            1
        } else {
            0
        }
    }
}
// Hold the omitted fractional units over a small common denominator.
// The sum is at most 2^41 and the multiplier below 2^54.
fn extend((num, den): (u128, u128), r: u64, q: u64) -> Option<(u128, u128)> {
    if r == 0 {
        return Some((num, den));
    }
    let (mut a, mut b) = (den as u64, q);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let factor = (q / a) as u128;
    let next = den * factor;
    if next >= 1 << 56 { None } else { Some((num * factor + r as u128 * (den / a as u128), next)) }
}

impl PreparedMap {
    /// Absolute tick to frames, including the negative pre-count.
    pub fn frame_at(&self, tick: Tick) -> Res<Projection<Frame>> {
        if tick.0.unsigned_abs() > 2 * LIMIT as u64 {
            return Err(Error::Range);
        }
        let row = &self.rows[self.rows.partition_point(|r| r.tick <= tick.0).saturating_sub(1)];
        let n = 4 * row.p * i128::from(tick.0 - row.tick) + row.origin();
        fractional::integer(n, 4 * i128::from(row.q), LIMIT, Frame)
    }
    /// Absolute frame to ticks.
    pub fn tick_at(&self, frame: Frame) -> Res<Projection<Tick>> {
        if frame.0.unsigned_abs() > LIMIT as u64 {
            return Err(Error::Range);
        }
        let row = &self.rows[self.frame_index(i128::from(frame.0) * G)];
        let n = 4 * i128::from(row.q) * i128::from(frame.0) - row.origin() + 4 * row.p * i128::from(row.tick);
        fractional::integer(n, 4 * row.p, 2 * LIMIT, Tick)
    }
    /// Index of the last eligible change, or zero before the first start.
    pub fn active_change(&self, frame: Frame) -> Res<usize> {
        if frame.0.unsigned_abs() > LIMIT as u64 {
            return Err(Error::Range);
        }
        Ok(self.frame_index(i128::from(frame.0) * G))
    }
    /// Prepare and drop off-thread. Optional [Estimate::map] costs at
    /// most n visits. Reserve n rows and, only for wide replay, linear
    /// scratch. Usually linear work, always linear for MIDI-only input,
    /// quadratic worst case. Poll before allocation and between rows.
    /// Visits exclude fixed work and polls. Bytes exclude inputs, stack
    /// and allocator metadata. Invalid input, storage failure, cancellation
    /// or either limit returns charges and no table. No implicit preflight.
    pub fn prepare(hz: u32, events: &[Change], limits: Limits, stop: Stop<'_>) -> Report<Self> {
        Resources::run(limits, |resources| Self::build(hz, events, resources, stop))
    }
    fn build(hz: u32, events: &[Change], resources: &mut Resources, mut stop: Stop<'_>) -> Checked<Self> {
        if !(8000..=768_000).contains(&hz) {
            return Err(Error::Rate.into());
        }
        if events.is_empty() {
            return Err(Error::Count.into());
        }
        stop.poll()?;
        let mut rows: Vec<Row> = resources.table(events.len())?;
        let (mut whole, mut frac, mut width) = (0u128, 0u128, 0u128);
        let mut exact = Residual::default();
        let mut small = Some((0, 1));

        for ev in events {
            stop.poll()?;
            resources.charge(1, 0)?;
            let t = ev.tick.0;
            if !(0..=2 * LIMIT).contains(&t) {
                return Err(Error::Range.into());
            }
            if let Some(prev) = rows.last() {
                if t <= prev.tick {
                    return Err(Error::Order.into());
                }
                let (w, f, r) = duration(prev, t);
                frac += f;
                whole += w + (frac >> 96);
                frac &= MASK;
                width += u128::from(r != 0);
                small = small.and_then(|v| extend(v, r, prev.q as u64));
            } else if t != 0 {
                return Err(Error::Order.into());
            }
            if whole > F as u128 || (whole == F as u128 && (frac != 0 || width != 0)) {
                return Err(Error::Range.into());
            }
            let (p, q) = ratio(hz, ev.tempo)?;
            // All integer queries compare 2q times the exact start with integers.
            // Split the 96-bit fraction to avoid overflowing the product.
            let m = 2 * q as u128;
            let product = ((((frac >> 64) * m) & 0xffff_ffff) << 64) + (frac as u64 as u128) * m;
            let cell = (((frac >> 64) * m) >> 32) + (product >> 96);
            let residue = product & MASK;
            let gap = U - residue;
            let uncertain = width > 0 && gap < width * m;
            if uncertain && small.is_none() {
                exact.advance(&rows, t, events.len(), resources, &mut stop)?;
                resources.charge(0, exact.limbs.len())?;
            }
            // Even codes preserve equality, odd codes identify open intervals.
            // Only whole, frac and the residual propagate to the next start.
            let code = if uncertain {
                let side = if let Some((a, d)) = small {
                    // Compare a*m/d with gap without a potentially 151-bit product.
                    let whole = (a / d) * m;
                    if whole > gap {
                        1
                    } else if gap - whole >= m {
                        -1
                    } else {
                        ((a % d) * m).cmp(&(d * (gap - whole))) as i128
                    }
                } else {
                    exact.compare(m, gap)
                };
                2 * (cell as i128 + 1) + side
            } else {
                2 * cell as i128 + i128::from(residue != 0 || width != 0)
            };

            // The omitted residual can carry across a grid boundary.
            let step = -(-code).div_euclid(4 * i128::from(q));
            if whole as i128 + step > F {
                return Err(Error::Range.into());
            }
            let phase = code - step * 4 * i128::from(q);
            rows.push(Row { p: p as i128, q: q as i64, tick: t, due: whole as i128 + step, phase });
        }
        Ok(Self { rows, hz })
    }
}
