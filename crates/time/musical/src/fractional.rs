use super::{Checked, Error, Failure, Frame, LIMIT, PreparedMap, Projection, Res, Tick};
pub(super) const G: i128 = 1 << 70;
pub(super) const F: i128 = G << 40;
pub(super) const T: i128 = F * 2;
// A grid coordinate plus a nonnegative remainder for the final cell.
#[derive(Clone, Copy, Debug)]
pub(super) struct Value {
    pub(super) base: i128,
    pub(super) rem: i128,
}
impl Value {
    fn bounded(self, limit: i128) -> Res<Self> {
        if self.base < -limit || self.base > limit || self.base == limit && self.rem != 0 { Err(Error::Range) } else { Ok(self) }
    }
    // Even = exact grid point. Odd = strictly inside the corresponding cell.
    pub(super) fn code(self) -> i128 {
        2 * self.base + i128::from(self.rem != 0)
    }
    // The smallest nonzero cell midpoint is 2^-71. All nonzero
    // outputs are normal. Encode nearest-even using only integer bits.
    fn bits(self) -> u64 {
        let n = self.code();
        if n == 0 {
            return 0;
        }
        let a = n.unsigned_abs();
        let top = a.ilog2();
        let mantissa = if top <= 52 {
            a << (52 - top)
        } else {
            let shift = top - 52;
            let m = a >> shift;
            let tail = a - (m << shift);
            let half = 1 << (shift - 1);
            m + u128::from(tail > half || (tail == half && m & 1 == 1))
        };
        (u64::from(n < 0) << 63) | ((u64::from(top + 1023 - 71 - 1) << 52) + mantissa as u64)
    }
    pub(super) fn nearest(self) -> i128 {
        let n = self.code();
        n.signum() * ((n.abs() + G) / (2 * G))
    }
}
fn input(bits: u64, pulses: bool) -> Res<i128> {
    let e = ((bits >> 52) & 2047) as i32;
    if e == 2047 {
        return Err(Error::Range);
    }
    let m = (bits & ((1 << 52) - 1)) | (u64::from(e != 0) << 52);
    let a = i128::from(m) * if pulses { 40 } else { 1 };
    let shift = e.max(1) - 1075 + 70;
    if shift > 59 {
        return Err(Error::Range);
    }
    let x = if shift >= 0 {
        a << shift
    } else if shift < -60 {
        0
    } else {
        (a + (1 << (-shift - 1))) >> (-shift)
    };
    if x > T {
        return Err(Error::Range);
    }
    Ok(if bits >> 63 != 0 { -x } else { x })
}

// a < d. Reduced products of two slopes are below 2^123.
// At each step 2*rem + a < 3*d. No wide data-dependent loop.
pub(super) fn mul_div(a: i128, b: i128, d: i128) -> (i128, i128) {
    if let Some(n) = a.checked_mul(b) {
        return (n / d, n % d);
    }
    let (mut out, mut rem) = (0, 0);
    for bit in (0..123).rev() {
        let n = 2 * rem + a * ((b >> bit) & 1);
        out = 2 * out + n / d;
        rem = n % d;
    }
    (out, rem)
}

// Shared affine evaluation for both directions and the revision pair.
// Rebase before multiplication. The grid result must fit even if the
// unreduced product of the absolute position and numerator would not.
#[derive(Debug, Clone, Copy)]
pub(super) struct Segment {
    pub(super) from: i128,
    pub(super) to: i128,
    pub(super) p: i128,
    pub(super) q: i128,
    pub(super) phase: i128,
}
impl Segment {
    pub(super) fn project(self, x: i128, limit: i128) -> Res<Value> {
        self.evaluate(x, limit, (0, false))
    }
    fn evaluate(self, x: i128, limit: i128, extra: (i128, bool)) -> Res<Value> {
        let y = x - self.from;
        let (part, r) = mul_div(y.rem_euclid(self.q), self.p, self.q);
        let n = 4 * r + self.phase + extra.0;
        let d = 4 * self.q;
        Value { base: self.to + y.div_euclid(self.q) * self.p + part + n.div_euclid(d), rem: n.rem_euclid(d) | i128::from(extra.1) }.bounded(limit)
    }
}
impl PreparedMap {
    pub(super) fn inverse(&self, x: i128) -> Res<Value> {
        self.inverse_segment(x)?.project(x, T)
    }
    fn inverse_segment(&self, x: i128) -> Res<Segment> {
        if !(-F..=F).contains(&x) {
            return Err(Error::Range);
        }
        let r = &self.rows[self.frame_index(x)];
        Ok(Segment { from: r.due, to: i128::from(r.tick) * G, p: i128::from(r.q), q: r.p, phase: -r.phase })
    }
    pub(super) fn at(&self, x: i128) -> Res<Value> {
        self.forward_segment(x)?.project(x, F)
    }
    // Only a fractional result. Never use this for exact placement.
    pub(super) fn estimate(&self, new: &Self, x: i128) -> Res<Value> {
        let old = self.inverse_segment(x)?;
        let t = old.project(x, T)?;
        let target = new.forward_segment(t.base)?;
        let (part, rem) = mul_div(t.rem, 4 * target.p, 4 * old.q);
        target.evaluate(t.base, i128::MAX, (part, rem != 0))
    }
    fn forward_segment(&self, x: i128) -> Res<Segment> {
        if !(-T..=T).contains(&x) {
            return Err(Error::Range);
        }
        let r = &self.rows[self.tick_index(x)];
        Ok(Segment { from: i128::from(r.tick) * G, to: r.due, p: r.p, q: i128::from(r.q), phase: r.phase })
    }
}

pub(super) fn integer<U>(n: i128, d: i128, limit: i64, unit: fn(i64) -> U) -> Res<Projection<U>> {
    if n.abs() > i128::from(limit) * d {
        return Err(Error::Range);
    }
    let base = n.div_euclid(d);
    let rem = n.rem_euclid(d);
    Ok(Projection {
        at_or_before: unit(base as i64),
        at_or_after: unit((base + i128::from(rem != 0)) as i64),
        nearest: unit(round_ratio(base, rem, d)),
    })
}

pub(super) fn round_ratio(base: i128, rem: i128, d: i128) -> i64 {
    (base + i128::from(2 * rem > d || (2 * rem == d && base >= 0))) as i64
}

/// A signed position in one revision. Keep this value until final placement.
#[derive(Clone, Copy, Debug)]
pub struct Position<U> {
    value: Value,
    nearest: U,
}
impl<U: Copy> Position<U> {
    /// Integer placement with exact halves away from zero.
    pub fn nearest(self) -> U {
        self.nearest
    }
    /// Binary64 view. Never use the view for placement or crossing decisions.
    pub fn as_f64(self) -> f64 {
        f64::from_bits(self.value.bits())
    }
    /// Signed difference before binary64 conversion. Use endpoints from the same revision.
    pub fn difference(self, earlier: Self) -> f64 {
        let n = self.value.code() - earlier.value.code();
        f64::from_bits(Value { base: n.div_euclid(2), rem: n.rem_euclid(2) }.bits())
    }
}

impl Position<Tick> {
    /// MIDI Clock pulse view for comparison with a binary64 follower estimate.
    /// Use the same returned bound for wrap and span. Not exact eligibility.
    pub fn as_pulses(self) -> f64 {
        let n = self.value.code();
        if n == 0 {
            return 0.0;
        }
        // Extend six bits so even the smallest nonzero code remains nonzero.
        let a = n.unsigned_abs() << 6;
        let top = (a / 40).ilog2();
        let dividend = a << (52u32.saturating_sub(top));
        let divisor = 40u128 << (top.saturating_sub(52));
        let m = dividend / divisor;
        let twice = 2 * (dividend % divisor);
        let mantissa = m + u128::from(twice > divisor || twice == divisor && m & 1 == 1);
        f64::from_bits((u64::from(n < 0) << 63) | ((u64::from(top + 1023 - 77 - 1) << 52) + mantissa as u64))
    }
}

/// A continuation estimate across revisions. Use [PreparedMap::place_in]
/// off-thread for exact integer placement.
#[derive(Clone, Copy, Debug)]
pub struct LiveFrame(Value);
impl LiveFrame {
    /// Fractional frame, within 2^-14 + 151 × 2^-70 frame per conversion.
    pub fn as_f64(self) -> f64 {
        f64::from_bits(self.0.bits())
    }
}

impl PreparedMap {
    // Eliminate the tested row on both branches. Each decision leaves
    // at most floor(previous length / 2) candidates (ADR 0007).
    fn governing(&self, mut eligible: impl FnMut(&super::Row) -> bool) -> usize {
        let (mut lo, mut hi) = (0, self.rows.len());
        while lo < hi {
            let mid = lo.midpoint(hi);
            if eligible(&self.rows[mid]) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo.saturating_sub(1)
    }
    pub(super) fn frame_index(&self, x: i128) -> usize {
        self.governing(|r| r.due <= x)
    }
    pub(super) fn tick_index(&self, x: i128) -> usize {
        self.governing(|r| i128::from(r.tick) * G <= x)
    }
    fn frames(&self, x: i128) -> Res<Position<Frame>> {
        let value = self.at(x)?;
        Ok(Position { value, nearest: Frame(value.nearest() as i64) })
    }
    /// Convert signed binary64 ticks, including pre-count positions.
    pub fn fractional_frame(&self, ticks: f64) -> Res<Position<Frame>> {
        self.frames(input(ticks.to_bits(), false)?)
    }
    /// Convert signed MIDI Clock pulses at 24 per quarter without pre-rounding.
    pub fn frame_at_pulse(&self, pulses: f64) -> Res<Position<Frame>> {
        self.frames(input(pulses.to_bits(), true)?)
    }
    /// Convert signed binary64 sample frames.
    pub fn fractional_tick(&self, frames: f64) -> Res<Position<Tick>> {
        let value = self.inverse(input(frames.to_bits(), false)?)?;
        Ok(Position { value, nearest: Tick(value.nearest() as i64) })
    }
    /// Continue a playing position at the same beat on a new, same-rate map.
    /// The base frame must be in range and the signed remainder strictly
    /// between -1 and 1. An uncertified output near the frame limit returns
    /// [Failure::UncertainRange]. Does not allocate or perform exact replay.
    pub fn reanchor(&self, new: &Self, base: Frame, remainder: f64) -> Checked<LiveFrame> {
        if self.hz != new.hz {
            return Err(Failure::RateMismatch);
        }
        let bits = remainder.to_bits();
        let magnitude = bits & (u64::MAX >> 1);
        if base.0.unsigned_abs() > LIMIT as u64
            || magnitude >= 1f64.to_bits()
            || (magnitude != 0 && ((base.0 == LIMIT && bits >> 63 == 0) || (base.0 == -LIMIT && bits >> 63 != 0)))
        {
            return Err(Error::Range.into());
        }
        let x = i128::from(base.0) * G + input(bits, false)?;

        let value = self.estimate(new, x)?;
        let margin = 2 * F - value.code().abs();
        if margin < -302 {
            return Err(Error::Range.into());
        }
        if margin < 302 {
            // Exact grid ingress and even codes certify both affine origins.
            let old = self.inverse_segment(x)?;
            let tick = old.project(x, T)?;
            let target = new.forward_segment(tick.base)?;
            if (magnitude != 0 && magnitude < ((1023u64 - 18) << 52)) || (old.phase | target.phase) & 1 != 0 {
                return Err(Failure::UncertainRange);
            }
            if margin < 0 {
                return Err(Error::Range.into());
            }
        }
        Ok(LiveFrame(value))
    }
}
