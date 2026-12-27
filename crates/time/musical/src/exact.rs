//! Joint threshold decisions for stored frames. No published pair data.
use super::{Checked, Error, F, Failure, Frame, G, LIMIT, Limits, PreparedMap, Report, Resources, Row, Stop, resources};
use super::{
    Res, Vec,
    fractional::{Segment, Value, mul_div, round_ratio},
};

impl PreparedMap {
    /// Place a stored frame at the same beat off-thread. Optional
    /// [crate::Estimate::placement] is constant time. Normally two searches
    /// with zero charges. A difficult boundary can require linear scratch
    /// and quadratic replay in the combined start count. Poll before
    /// lookup and between replay rows. Visits exclude searches, fixed work
    /// and polls. Bytes exclude pinned maps, stack and allocator metadata.
    /// Rate, range, storage, limit or cancellation failures return charges
    /// without a placement. No approximate fallback.
    pub fn place_in(&self, new: &Self, frame: Frame, limits: Limits, stop: Stop<'_>) -> Report<Frame> {
        Resources::run(limits, |resources| self.place_stored(new, frame, resources, stop))
    }
    fn place_stored(&self, new: &Self, frame: Frame, resources: &mut Resources, mut stop: Stop<'_>) -> Checked<Frame> {
        if self.hz != new.hz {
            return Err(Failure::RateMismatch);
        }
        if frame.0.unsigned_abs() > LIMIT as u64 {
            return Err(Error::Range.into());
        }
        stop.poll()?;
        let x = i128::from(frame.0) * G;
        let estimate = self.estimate(new, x)?;
        let n = estimate.code();
        // Same rate, integer input: at most 50.75 grid units of error.
        // Compare before range rejection so a representative just outside
        // the domain cannot hide an exactly valid endpoint.
        let margin = 2 * F - n.abs();
        if margin < -102 {
            return Err(Error::Range.into());
        }
        let lo = n.div_euclid(2 * G);
        let half = 2 * lo + 1;
        let edge = margin <= 102;
        if !edge && (n - half * G).abs() > 102 {
            return Ok(Frame(estimate.nearest() as i64));
        }
        let target = if edge { 2 * i128::from(LIMIT) * n.signum() } else { half };
        let i = self.frame_index(x);
        let j = new.tick_index(self.inverse(x)?.base);
        let a = &self.rows[i];
        let b = &new.rows[j];
        // Two independently built identical prefixes at the frame limit
        // need no denominator growth. Never make behavior depend on pointers.
        if edge && i == j {
            let mut same = true;
            for (l, r) in self.rows[..=i].iter().zip(&new.rows) {
                stop.poll()?;
                resources.charge(1, 0)?;
                if l != r {
                    same = false;
                    break;
                }
            }
            if same {
                return Ok(frame);
            }
        }
        let mut sum = Sum::new(resources);
        sum.prefix(&self.rows[..=i], 0, i + j, &mut stop)?;
        sum.prefix(&new.rows[..=j], 1, i + j, &mut stop)?;
        stop.poll()?;
        let side = sum.compare(a, b, frame, target, 0)?;
        if edge {
            if side == n.signum() {
                return Err(Error::Range.into());
            }
            return Ok(Frame((target / 2) as i64));
        }
        Ok(Frame((lo + i128::from(side > 0 || side == 0 && half > 0)) as i64))
    }
}

// Two nonnegative sums of proper remainders over a common denominator.
// Keep small repeated denominators cheap. Promote once, then extend by
// one factor per nonzero duration. All limbs are little endian.
struct Sum<'a> {
    whole: [i128; 2],
    small: [u128; 3],
    limbs: Vec<[u32; 3]>,
    resources: &'a mut Resources,
}
impl<'a> Sum<'a> {
    fn new(resources: &'a mut Resources) -> Self {
        Self { whole: [0; 2], small: [0, 0, 1], limbs: Vec::new(), resources }
    }
    fn prefix(&mut self, rows: &[Row], index: usize, count: usize, stop: &mut Stop<'_>) -> Checked<()> {
        for window in rows.windows(2) {
            stop.poll()?;
            self.resources.charge(1, 0)?;
            let r = &window[0];
            let n = i128::from(window[1].tick - r.tick) * r.p;
            let q = i128::from(r.q);
            self.whole[index] += n / q;
            let rem = n % q;
            if rem != 0 {
                self.add(index, rem as u128, q as u128, count)?
            }
        }
        Ok(())
    }
    fn add(&mut self, index: usize, r: u128, q: u128, count: usize) -> Checked<()> {
        if self.limbs.is_empty() {
            let d = self.small[2];
            let (mut a, mut b) = (d, q);
            while b != 0 {
                (a, b) = (b, a % b)
            }
            let factor = q / a;
            if d * factor < 1 << 56 {
                for v in &mut self.small {
                    *v *= factor;
                }
                self.small[index] += r * (d / a);
                return Ok(());
            }
            self.limbs = self.resources.reserve(resources::slots(count))?;
            push(&mut self.limbs, self.small)?;
        }
        self.resources.charge(0, self.limbs.len())?;
        let mut carry = [0u128; 3];
        for limb in &mut self.limbs {
            carry[index] += u128::from(limb[2]) * r;
            for k in 0..3 {
                carry[k] += u128::from(limb[k]) * q;
                limb[k] = carry[k] as u32;
                carry[k] >>= 32;
            }
        }
        push(&mut self.limbs, carry)?;
        Ok(())
    }

    // For old and new origins A,B, decide the sign of
    // 2 pb [qa (frame-A) + pa (Ta-Tb)] + pa qb (2B-h).
    // h is twice the requested threshold. Clear the shared denominator
    // and stream signed base-2^32 digits through this expression.
    fn compare(&mut self, a: &Row, b: &Row, frame: Frame, h: i128, offset: i128) -> Checked<i128> {
        self.resources.charge(0, self.limbs.len())?;
        let mut carry = [0i128; 6];
        // The batch threshold may occupy up to 125 bits. Subtract
        // its high part two radix digits after the low part.
        let mut delay = [0i128; 2];
        let mut sign = 0;
        let mut visit = |[x, y, d]: [u32; 3]| {
            let d = i128::from(d);
            let xa = digit((i128::from(frame.0) - self.whole[0]) * d - i128::from(x), &mut carry[0]);
            let dt = digit(i128::from(a.tick - b.tick) * d, &mut carry[1]);
            let t = digit(xa * i128::from(a.q) + dt * a.p, &mut carry[2]);
            let yb = digit((2 * self.whole[1] - h) * d + 2 * i128::from(y), &mut carry[3]);
            let v = digit(yb * a.p, &mut carry[4]);
            let correction = (offset % (1 << 64)) * d + delay[0];
            delay = [delay[1], (offset / (1 << 64)) * d];
            let z = digit(2 * b.p * t + i128::from(b.q) * v - correction, &mut carry[5]);
            if z != 0 {
                sign = z.signum()
            }
        };
        if self.limbs.is_empty() {
            for shift in [0, 32, 64, 96] {
                visit(self.small.map(|x| (x >> shift) as u32))
            }
        } else {
            for &limb in &self.limbs {
                visit(limb);
            }
        }
        // Each stage adds at most three carry digits. The longest chain
        // is four stages. Flush with zeros, without scanning for a sentinel.
        for _ in 0..12 {
            visit([0; 3])
        }
        debug_assert_eq!(carry, [0; 6]);
        Ok(sign)
    }
}
fn push(limbs: &mut Vec<[u32; 3]>, mut carry: [u128; 3]) -> Checked<()> {
    while carry != [0; 3] {
        if limbs.len() == limbs.capacity() {
            return Err(Error::Storage.into());
        }
        limbs.push(carry.map(|x| x as u32));
        carry = carry.map(|x| x >> 32);
    }
    Ok(())
}
// Truncate toward zero. A signed digit is strictly smaller in magnitude
// than the radix, so the highest nonzero digit determines the sign.
fn digit(value: i128, carry: &mut i128) -> i128 {
    let n = value + *carry;
    *carry = n / (1 << 32);
    n % (1 << 32)
}

/// An edit-local mapping for many stored positions. Prepare and drop off-thread.
/// Successful placements are monotone non-decreasing, including ties.
#[derive(Debug)]
pub struct Retime {
    segments: Vec<Segment>,
    beyond: i128,
}

impl Retime {
    /// Prepare and drop off-thread. Optional [crate::Estimate::retime]
    /// is constant time. Reserve at most n−1 union rows for n combined
    /// starts, plus linear scratch if necessary. O(n log n) traversal,
    /// O(n²) worst case with replay. Poll before allocation and between
    /// rows. Visits exclude searches, fixed work and polls. Bytes exclude
    /// pinned maps, stack and allocator metadata. Rate mismatch, storage
    /// failure, limits or cancellation return charges without a context.
    pub fn prepare(old: &PreparedMap, new: &PreparedMap, limits: Limits, stop: Stop<'_>) -> Report<Self> {
        Resources::run(limits, |resources| Self::build(old, new, resources, stop))
    }
    fn build(old: &PreparedMap, new: &PreparedMap, resources: &mut Resources, mut stop: Stop<'_>) -> Checked<Self> {
        if old.hz != new.hz {
            return Err(Failure::RateMismatch);
        }
        let count = old.rows.len() + new.rows.len() - 1;
        stop.poll()?;
        let mut segments = resources.table(count)?;
        let mut beyond = i128::from(LIMIT) + 1;
        let mut sum = Sum::new(resources);
        let mut identical = true;
        let (mut i, mut j, mut through_i, mut through_j) = (0, 0, 0, 0);
        loop {
            stop.poll()?;
            sum.resources.charge(1, 0)?;
            let a = &old.rows[i];
            let b = &new.rows[j];
            let t = i128::from(a.tick.max(b.tick)) * G;
            // A later knot cannot re-enter the frame domain.
            let Ok(left) = old.at(t) else { break };
            let x = left.base / G;
            let step = i128::from(left.base % G != 0 || left.rem != 0);
            let Ok(right) = new.at(t) else {
                beyond = x + step;
                break;
            };
            let y = right.base / G;
            let p = b.p * i128::from(a.q);
            let q = a.p * i128::from(b.q);

            // z = 2q(B-y) - 2p(A-x). Each phase representative errs
            // by at most one unit before the final division by 2G.
            let (l, lr) = term(left, a, b.p);
            let (r, rr) = term(right, b, a.p);
            let cell = r - l + (rr - lr).div_euclid(2 * G);
            let tail = (rr - lr).rem_euclid(2 * G);
            let error = a.p * (b.phase & 1) + b.p * (a.phase & 1);
            // Cancel the common rate factors BEFORE deciding ambiguity.
            // Only multiples of the gcd are thresholds of the reduced ratio.
            let common = joint_divisor(a, b, p, q);
            let lower = cell.div_euclid(common);
            let offset = cell.rem_euclid(common);
            let low = offset == 0 && tail <= error;
            let high = offset == common - 1 && 2 * G - tail <= error;
            identical &= p == q;
            let code = if identical {
                0
            } else if error == 0 {
                2 * lower + i128::from(tail != 0 || offset != 0)
            } else if !low && !high {
                2 * lower + 1
            } else {
                let threshold = cell + i128::from(high);
                sum.prefix(&old.rows[through_i..=i], 0, count - 1, &mut stop)?;
                sum.prefix(&new.rows[through_j..=j], 1, count - 1, &mut stop)?;
                through_i = i;
                through_j = j;
                let side = sum.compare(a, b, Frame(x as i64), 2 * y, threshold)?;
                2 * (lower + i128::from(high)) + side
            };
            let p = p / common;
            let q = q / common;
            segments.push(Segment { from: x + step, to: y, p, q, phase: code + 4 * p * step });
            let next_a = old.rows.get(i + 1).map_or(i64::MAX, |r| r.tick);
            let next_b = new.rows.get(j + 1).map_or(i64::MAX, |r| r.tick);
            if next_a.min(next_b) == i64::MAX {
                break;
            }
            i += usize::from(next_a <= next_b);
            j += usize::from(next_b <= next_a);
        }
        Ok(Self { segments, beyond })
    }

    /// Exact signed placement with no allocation or replay per call.
    pub fn place(&self, frame: Frame) -> Res<Frame> {
        let x = i128::from(frame.0);
        if x < -i128::from(LIMIT) || x >= self.beyond {
            return Err(Error::Range);
        }
        let i = self.segments.partition_point(|r| r.from <= x).saturating_sub(1);
        let segment = self.segments[i];
        let v = segment.project(x, i128::from(LIMIT))?;
        Ok(Frame(round_ratio(v.base, v.rem, 4 * segment.q)))
    }
}

// Divide before multiplying to keep each intermediate in range.
fn term(v: Value, row: &Row, factor: i128) -> (i128, i128) {
    let raw = (v.base % G) * 4 * i128::from(row.q) + v.rem;
    let (part, tail) = mul_div(raw % (2 * G), factor, 2 * G);
    (raw / (2 * G) * factor + part, tail)
}

// Both cross products are positive. For wide products, each row is
// reduced so shared primes can only come from both numerators or both
// denominators (ADR 0006).
fn joint_divisor(a: &Row, b: &Row, p: i128, q: i128) -> i128 {
    if (p | q) <= i128::from(u64::MAX) {
        return super::gcd(p as u128, q as u128) as i128;
    }
    (super::gcd(a.p as u128, b.p as u128) * super::gcd(a.q as u128, b.q as u128)) as i128
}

#[test]
fn reduced_rows_preserve_the_joint_divisor() {
    use super::{Change, Limit::AtMost, Tempo, Tick};

    fn direct(mut a: i128, mut b: i128) -> i128 {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    }

    let tempos = [
        Tempo::Micros(500_000),
        Tempo::Micros(499_999),
        Tempo::Hundredths(12_345),
        Tempo::Binary64(120.0),
        Tempo::Binary64(5.0_f64.next_up()),
        Tempo::Binary64(999.9),
    ];
    let limits = Limits { bytes: AtMost(4096), visits: AtMost(1000) };
    let mut changes = [Change { tick: Tick(0), tempo: tempos[0] }; 6];
    for (i, tempo) in tempos.into_iter().enumerate() {
        changes[i] = Change { tick: Tick(i as i64), tempo };
    }
    let map = PreparedMap::prepare(767_999, &changes, limits, Stop::Never).result.unwrap();
    assert!(map.rows.iter().any(|r| r.p > i128::from(u64::MAX)));
    for a in &map.rows {
        assert_eq!(direct(a.p, i128::from(a.q)), 1);
        for b in &map.rows {
            let p = b.p * i128::from(a.q);
            let q = a.p * i128::from(b.q);
            assert_eq!(joint_divisor(a, b, p, q), direct(p, q));
        }
    }
}
