#![no_std]
#![forbid(unsafe_code)]
//! Exact integer projections between signed ticks and frames.
//! Prepare and retire snapshots off the render thread. Use nearest for
//! placement and the first eligible frame for crossing a tempo boundary.
//!
//! ```rust
//! use transit_time_musical::{Change, Frame, PreparedMap, Tempo, Tick};
//! let changes = [
//!     Change { tick: Tick(0), tempo: Tempo::Binary64(159.0) },
//!     Change { tick: Tick(53), tempo: Tempo::Hundredths(12_000) },
//! ];
//! let map = PreparedMap::prepare(48_000, &changes).unwrap();
//! assert_eq!(map.frame_at(Tick(53)).unwrap().at_or_after, Frame(1000));
//! assert_eq!(map.active_change(Frame(999)).unwrap(), 0);
//! assert_eq!(map.active_change(Frame(1000)).unwrap(), 1);
//! assert_eq!(map.tick_at(Frame(1000)).unwrap().at_or_before, Tick(53));
//! ```

extern crate alloc;
use alloc::vec::Vec;

/// Signed position in units of 1/960 quarter note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tick(pub i64);
/// Signed position in sample frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Frame(pub i64);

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
    /// Tempo tempo, in the inclusive range 5 to 1000 BPM.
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
    /// Expected 1 to 10,001 changes.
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
}
const LIMIT: i64 = 1 << 40;
const MAX: usize = 10_001;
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
    let (mut a, mut b) = (p, q);
    while b != 0 {
        (a, b) = (b, a % b)
    }
    Ok((p / a, (q / a) as u64))
}
#[derive(Debug, PartialEq)]
struct Row {
    p: i128,
    intercept: i128,
    q: i64,
    tick: i64,
    due: i64,
}
fn project<T>(n: i128, d: i128, bound: i64, unit: fn(i64) -> T) -> Res<Projection<T>> {
    if n.abs() > d * bound as i128 {
        return Err(Error::Range);
    }
    let lo = n.div_euclid(d) as i64;
    let rem = n.rem_euclid(d);
    Ok(Projection {
        at_or_before: unit(lo),
        at_or_after: unit(lo + i64::from(rem != 0)),
        nearest: unit(lo + i64::from(2 * rem > d || (2 * rem == d && n >= 0))),
    })
}
impl Row {
    fn frame(&self, t: i64) -> Res<Projection<Frame>> {
        if t.unsigned_abs() > 2 * LIMIT as u64 {
            return Err(Error::Range);
        }
        project(4 * self.p * t as i128 + self.intercept, 4 * self.q as i128, LIMIT, Frame)
    }
    fn tick(&self, f: i64) -> Res<Projection<Tick>> {
        if f.unsigned_abs() > LIMIT as u64 {
            return Err(Error::Range);
        }
        project(4 * self.q as i128 * f as i128 - self.intercept, 4 * self.p, 2 * LIMIT, Tick)
    }
}
// Divide a positive duration into whole frames, 96 fractional bits and
// a remainder in units of 2^-96 / q. No 200-bit product.
fn duration(row: &Row, end: i64) -> (u128, u128, u64) {
    let n = (end - row.tick) as u128 * row.p as u128;
    let q = row.q as u128;
    let a = (n % q) << 48;
    let b = (a % q) << 48;
    (n / q, ((a / q) << 48) + (b / q), (b % q) as u64)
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
    fn advance(&mut self, rows: &[Row], end: i64, count: usize) -> Res<()> {
        if self.limbs.is_empty() {
            self.limbs = reserved((53 * count + 128).div_ceil(32))?;
            self.limbs.push((0, 1));
        }
        for i in self.through..rows.len() {
            let row = &rows[i];
            let next = rows.get(i + 1).map_or(end, |r| r.tick);
            let (_, _, r) = duration(row, next);
            if r == 0 {
                continue;
            }
            let (mut a, mut d) = (0u128, 0u128);

            for (x, y) in &mut self.limbs {
                a += *x as u128 * row.q as u128 + *y as u128 * r as u128;
                d += *y as u128 * row.q as u128;
                (*x, *y) = (a as u32, d as u32);
                a >>= 32;
                d >>= 32;
            }
            while a != 0 || d != 0 {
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
// The sum is below 10,001 and the multiplier below 2^54.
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
    if next >= 1 << 58 { None } else { Some((num * factor + r as u128 * (den / a as u128), next)) }
}
impl PreparedMap {
    /// Project an absolute tick. Negative ticks use the first rate.
    /// Reject coordinates outside +/- 2^41 ticks or +/- 2^40 frames.
    pub fn frame_at(&self, tick: Tick) -> Result<Projection<Frame>, Error> {
        let i = self.rows.partition_point(|s| s.tick <= tick.0).saturating_sub(1);
        self.rows[i].frame(tick.0)
    }
    /// Project an absolute frame, with the same limits as [Self::frame_at].
    pub fn tick_at(&self, frame: Frame) -> Result<Projection<Tick>, Error> {
        self.rows[self.active_change(frame)?].tick(frame.0)
    }
    /// Index of the last change due at this frame, including coincident starts.
    /// Before zero return index zero. Only the frame input limit applies.
    pub fn active_change(&self, frame: Frame) -> Result<usize, Error> {
        if frame.0.unsigned_abs() > LIMIT as u64 {
            return Err(Error::Range);
        }
        Ok(self.rows.partition_point(|s| s.due <= frame.0).saturating_sub(1))
    }
    /// Build a complete snapshot from strictly increasing starts beginning at zero.
    /// Requires an allocator. Exact replay may cost quadratic time in the change count.
    pub fn prepare(hz: u32, events: &[Change]) -> Result<Self, Error> {
        if !(8000..=768_000).contains(&hz) {
            return Err(Error::Rate);
        }
        if events.is_empty() || events.len() > MAX {
            return Err(Error::Count);
        }
        let mut rows: Vec<Row> = reserved(events.len())?;
        let (mut whole, mut frac, mut width) = (0u128, 0u128, 0u128);
        let mut exact = Residual::default();
        let mut small = Some((0, 1));

        for ev in events {
            let t = ev.tick.0;
            if !(0..=2 * LIMIT).contains(&t) {
                return Err(Error::Range);
            }
            if let Some(prev) = rows.last() {
                if t <= prev.tick {
                    return Err(Error::Order);
                }
                let (w, f, r) = duration(prev, t);
                frac += f;
                whole += w + (frac >> 96);
                frac &= MASK;
                width += u128::from(r != 0);
                small = small.and_then(|v| extend(v, r, prev.q as u64));
            } else if t != 0 {
                return Err(Error::Order);
            }
            if whole > LIMIT as u128 || (whole == LIMIT as u128 && (frac != 0 || width != 0)) {
                return Err(Error::Range);
            }
            let (p, q) = ratio(hz, ev.tempo)?;
            // All integer queries compare 2q times the exact start with integers.
            // Split the 96-bit fraction to avoid overflowing the product.
            let m = 2 * q as u128;
            let product = ((((frac >> 64) * m) & 0xffff_ffff) << 64) + (frac as u64 as u128) * m;
            let cell = whole * m + (((frac >> 64) * m) >> 32) + (product >> 96);
            let residue = product & MASK;
            let gap = U - residue;
            let uncertain = width > 0 && gap < width * m;
            if uncertain && small.is_none() {
                exact.advance(&rows, t, events.len())?;
            }
            // Even codes preserve equality, odd codes identify open intervals.
            // Only whole, frac and the residual propagate to the next start.
            let code = if uncertain {
                let side = if let Some((a, d)) = small { (a * m).cmp(&(d * gap)) as i128 } else { exact.compare(m, gap) };
                2 * (cell as i128 + 1) + side
            } else {
                2 * cell as i128 + i128::from(residue != 0 || width != 0)
            };
            let due = project(code, 4 * q as i128, LIMIT, Frame)?.at_or_after.0;
            rows.push(Row { p: p as i128, intercept: code - 4 * p as i128 * t as i128, q: q as i64, tick: t, due });
        }
        Ok(Self { rows })
    }
}
