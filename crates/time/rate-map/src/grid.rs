use crate::{Error, LIMIT};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Ticks,
    Pulses,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quantized {
    pub bits: u64,
    pub unit: Unit,
    pub code: i128,
    /// Exact input minus result, in ticks as mantissa times two to exponent.
    pub residual: (i128, i32),
}
/// Explicit nearest-even conversion. Inputs outside the supported domain refuse.
pub fn quantize(value: f64, unit: Unit) -> Result<Quantized, Error> {
    let bits = value.to_bits();
    let exp = ((bits >> 52) & 2047) as i32;
    let m = i128::from((bits & ((1 << 52) - 1)) | (u64::from(exp > 0) << 52)) * if unit == Unit::Pulses { 40 } else { 1 };
    let shift = exp.max(1) - 1075 + 70;
    let sign = if bits >> 63 != 0 { -1 } else { 1 };
    let (code, tail) = if shift >= 0 {
        if shift > 59 {
            return Err(Error::Range);
        }
        (m << shift, 0)
    } else if shift < -60 {
        (0, m)
    } else {
        let d = 1i128 << (-shift);
        let q = m / d;
        let r = m % d;
        let rounded = q + i128::from(r * 2 > d || (r * 2 == d && q & 1 == 1));
        (rounded, m - rounded * d)
    };
    if code > LIMIT {
        return Err(Error::Range);
    }
    Ok(Quantized { bits, unit, code: sign * code, residual: if tail == 0 { (0, 0) } else { (sign * tail, shift - 70) } })
}
pub fn exact(value: f64, unit: Unit) -> Result<i128, Error> {
    let q = quantize(value, unit)?;
    if q.residual.0 != 0 {
        return Err(Error::OffGrid);
    }
    Ok(q.code)
}

/// Convert a signed code to a nearest-even binary64 tick view.
pub fn ticks(code: i128) -> Result<f64, Error> {
    if !(-LIMIT..=LIMIT).contains(&code) {
        return Err(Error::Range);
    }
    if code == 0 {
        return Ok(0.0);
    }
    let n = code.unsigned_abs();
    let top = n.ilog2();
    let significand = if top <= 52 {
        n << (52 - top)
    } else {
        let drop = top - 52;
        let q = n >> drop;
        let rem = n - (q << drop);
        let half = 1u128 << (drop - 1);
        q + u128::from(rem > half || (rem == half && q & 1 != 0))
    };
    Ok(f64::from_bits((u64::from(code < 0) << 63) | ((u64::from(top + 1022 - 70) << 52) + significand as u64)))
}
