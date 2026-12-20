//! Private qualification driver. The build script splices in the integer
//! crate's exact prefix filter, rate decoder and residual accumulator.
#![forbid(unsafe_code)]
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use std::{alloc::System, hint::black_box, time::Instant};
use transit_time_musical::{Change, Error, Frame, PreparedMap, Tempo, Tick};
#[global_allocator]
static ALLOC: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;
const G: i128 = 1 << 70;
const F: i128 = G << 40;
const T: i128 = 2 * F;
const MAX: usize = 98_304;
const WORK: usize = 331_380_000;

#[derive(Debug)]
struct Row {
    p: i128,
    phase: i128,
    due: i128,
    q: i64,
    tick: i64,
}
#[derive(Debug)]
struct Map {
    rows: Vec<Row>,
    work: usize,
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

// SHARED

// A grid coordinate plus a nonnegative remainder for the final cell.
#[derive(Clone, Copy, Debug)]
struct Value {
    base: i128,
    rem: i128,
}
impl Value {
    fn bounded(self, limit: i128) -> Res<Self> {
        if self.base < -limit || self.base > limit || self.base == limit && self.rem != 0 { Err(Error::Range) } else { Ok(self) }
    }
    // Even = exact grid point. Odd = strictly inside the corresponding cell.
    fn code(self) -> i128 {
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
    fn nearest(self) -> i128 {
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
fn mul_div(a: i128, b: i128, d: i128) -> (i128, i128) {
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
#[derive(Clone, Copy)]
struct Segment {
    from: i128,
    to: i128,
    p: i128,
    q: i128,
    phase: i128,
}
impl Segment {
    fn project(self, x: i128, limit: i128) -> Res<Value> {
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
fn transfer(pair: &[Segment], f: i128) -> Res<Value> {
    if !(-F..=F).contains(&f) {
        return Err(Error::Range);
    }
    pair[pair.partition_point(|r| r.from <= f).saturating_sub(1)].project(f, F)
}
impl Map {
    fn inverse(&self, x: i128) -> Res<Value> {
        self.inverse_segment(x)?.project(x, T)
    }
    fn inverse_segment(&self, x: i128) -> Res<Segment> {
        if !(-F..=F).contains(&x) {
            return Err(Error::Range);
        }
        let r = &self.rows[self.rows.partition_point(|r| r.due <= x).saturating_sub(1)];
        Ok(Segment { from: r.due, to: i128::from(r.tick) * G, p: i128::from(r.q), q: r.p, phase: -r.phase })
    }
    fn at(&self, x: i128) -> Res<Value> {
        self.forward_segment(x)?.project(x, F)
    }
    // Only a fractional result. Never use this for exact placement.
    fn reanchor(&self, new: &Self, x: i128) -> Res<Value> {
        let old = self.inverse_segment(x)?;
        let t = old.project(x, T)?;
        let target = new.forward_segment(t.base)?;
        let (part, rem) = mul_div(t.rem, 4 * target.p, 4 * old.q);
        target.evaluate(t.base, F, (part, rem != 0))
    }
    fn forward_segment(&self, x: i128) -> Res<Segment> {
        if !(-T..=T).contains(&x) {
            return Err(Error::Range);
        }
        let r = &self.rows[self.rows.partition_point(|r| i128::from(r.tick) * G <= x).saturating_sub(1)];
        Ok(Segment { from: i128::from(r.tick) * G, to: r.due, p: r.p, q: i128::from(r.q), phase: r.phase })
    }
}

mod proof;
fn main() {
    proof::run()
}
