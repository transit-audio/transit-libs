use crate::{Read, frame::Bits};

/// Coding family selected for a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One sample repeated.
    Constant,
    /// Direct signed codes.
    Verbatim,
    /// Fixed finite differences.
    Fixed,
    /// Explicit linear predictor.
    Lpc,
}
/// Coding facts for one subframe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subframe {
    /// Sample coding family.
    pub kind: Kind,
    /// Predictor order, zero for direct coding.
    pub order: u8,
    /// Coefficient precision, zero outside LPC.
    pub precision: u8,
    /// Number of low zeros restored.
    pub wasted: u8,
    /// Raw residual coding method if present.
    pub rice_method: Option<u8>,
    /// Logarithm of the partition count, zero outside predictive coding.
    pub partition_order: u8,
    /// At least one partition uses raw residuals.
    pub escape: bool,
    /// At least one escaped partition has zero width.
    pub zero_escape: bool,
}

pub(crate) fn fits(x: i64, depth: u8) -> bool {
    let top = 1i64 << (depth - 1);
    (-top..top).contains(&x)
}

pub(crate) fn decode(input: &mut Bits<'_>, data: &mut [i64], width: u8) -> Read<Subframe> {
    let start = input.mark();
    if input.get(1)? != 0 {
        return Err(start.err("F.SubZero"));
    }
    let at = input.mark();
    let (kind, order) = match input.get(6)? as u8 {
        0 => (Kind::Constant, 0),
        1 => (Kind::Verbatim, 0),
        v @ 8..=12 => (Kind::Fixed, v - 8),
        v @ 32..=63 => (Kind::Lpc, v - 31),
        _ => return Err(at.err("U.SubType")),
    };
    if usize::from(order) > data.len() {
        return Err(at.err("F.Order"));
    }
    let flag = input.mark();
    let wasted = if input.get(1)? == 0 {
        0
    } else if width <= 1 {
        return Err(flag.err("F.Wasted"));
    } else {
        1 + input.unary(u64::from(width - 2), "F.Wasted")? as u8
    };
    let depth = width - wasted;
    let mut facts = Subframe { kind, order, wasted, precision: 0, rice_method: None, partition_order: 0, escape: false, zero_escape: false };
    match kind {
        Kind::Constant => data.fill(input.signed(depth)?),
        Kind::Verbatim => {
            for value in data.iter_mut() {
                *value = input.signed(depth)?
            }
        }
        _ => predict(input, data, depth, &mut facts)?,
    }
    for value in data {
        *value <<= wasted
    }
    Ok(facts)
}

fn rice(input: &mut Bits<'_>, k: u8) -> Read<i64> {
    let limit = u64::from(u32::MAX) - 1;
    let quotient = input.unary(limit >> k, "F.Rice")?;
    let at = input.mark();
    let code = (quotient << k) | input.get(k)?;
    if code > limit {
        return Err(at.err("F.ResidualRange"));
    }
    let magnitude = (code >> 1) as i64;
    Ok(if code & 1 == 0 { magnitude } else { !magnitude })
}

fn predict(input: &mut Bits<'_>, data: &mut [i64], depth: u8, facts: &mut Subframe) -> Read<()> {
    let order = usize::from(facts.order);
    for x in &mut data[..order] {
        *x = input.signed(depth)?
    }
    let mut storage = [0i64; 32];
    let coeff = &mut storage[..order];
    let shift = if facts.kind == Kind::Fixed {
        let fixed: &[i64] = match order {
            0 => &[],
            1 => &[1],
            2 => &[2, -1],
            3 => &[3, -3, 1],
            _ => &[4, -6, 4, -1],
        };
        coeff.copy_from_slice(fixed);
        0
    } else {
        let at = input.mark();
        facts.precision = input.get(4)? as u8 + 1;
        if facts.precision == 16 {
            return Err(at.err("F.Precision"));
        }
        let at = input.mark();
        let shift = input.signed(5)?;
        if shift < 0 {
            return Err(at.err("F.Shift"));
        }
        for c in coeff.iter_mut() {
            *c = input.signed(facts.precision)?
        }
        shift
    };
    let at = input.mark();
    let method = input.get(2)? as u8;
    if method > 1 {
        return Err(at.err("U.Residual"));
    }
    facts.rice_method = Some(method);
    let at = input.mark();
    facts.partition_order = input.get(4)? as u8;
    let parts = 1usize << facts.partition_order;
    let size = data.len() / parts;
    if size <= order || size * parts != data.len() {
        return Err(at.err("F.Partition"));
    }
    let mut index = order;
    for part in 1..=parts {
        let k = input.get(4 + method)? as u8;
        let raw = if k == (1 << (4 + method)) - 1 {
            facts.escape = true;
            let width = input.get(5)? as u8;
            facts.zero_escape |= width == 0;
            Some(width)
        } else {
            None
        };
        while index < part * size {
            let sample = input.mark();
            let delta = match raw {
                Some(n) => input.signed(n)?,
                None => rice(input, k)?,
            };
            // Only width-checked history enters the sum. Even for 33-bit
            // side samples, 32 products of magnitude <= 2^46 fit in i64,
            // with ample headroom for the signed residual.
            let history = &data[index - order..index];
            let sum: i64 = coeff.iter().zip(history.iter().rev()).map(|(c, x)| c * x).sum();
            let x = (sum >> shift) + delta;
            if !fits(x, depth) {
                return Err(sample.err("F.SampleRange"));
            }
            data[index] = x;
            index += 1;
        }
    }
    Ok(())
}
