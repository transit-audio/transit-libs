//! Experimental kernels. No public package or dispatch decision.
use transit_math_portable::f32 as p;

pub const EXP: u8 = 0;
pub const LOG: u8 = 1;
pub const DB: u8 = 2;
pub const PITCH: u8 = 3;
pub const POW: u8 = 4;
pub const FIX: u8 = 5;
pub const QUARTER: u8 = 6;
pub const SQUARE: u8 = 7;
pub const ROOT: u8 = 8;
pub const THREE_HALVES: u8 = 9;
pub const CUBE: u8 = 10;
pub const FAST: u8 = 0;
pub const WIDE: u8 = 1;
pub const PORT: u8 = 2;
pub const STD: u8 = 3;

#[inline(always)]
fn power_of_two(n: i32) -> f32 {
    f32::from_bits(((n + 127) as u32) << 23)
}

// On [0,1] use the Taylor coefficients of 2^r except for the last
// coefficient, which collects the entire remaining mass at r=1.
#[inline(always)]
pub fn fast_exp(x: f32) -> f32 {
    let nearest = (x + 12582912.) - 12582912.;
    let n = nearest - f32::from(nearest > x);
    let r = x - n;
    let poly = 1.
        + r * (0.6931471805599453
            + r * (0.2402265069591007
                + r * (0.055504108664821576 + r * (0.009618129107628477 + r * (0.0013333558146428441 + r * 0.0001707188938611104)))));
    poly * power_of_two(n as i32)
}
#[inline(always)]
pub fn wide_exp(x: f64) -> f32 {
    let n = (x + 6755399441055744.) - 6755399441055744.;
    let t = (x - n) * core::f64::consts::LN_2;
    let mut v = 1.;
    for i in (1..=11).rev() {
        v = 1. + t * (1. / i as f64) * v;
    }
    (v * f64::from(power_of_two(n as i32))) as f32
}
// Fold at 1.5. ln(m) = 2 * atanh((m-1)/(m+1)).
#[inline(always)]
fn reduce(x: f32) -> (f32, f32) {
    let b = x.to_bits();
    let adjust = (b & 0x7fffff >= 0x400000) as u32;
    let m = f32::from_bits((b & 0x7fffff) | ((127 - adjust) << 23));
    (m, ((b >> 23) as i32 - 127 + adjust as i32) as f32)
}
#[inline(always)]
pub fn fast_log(x: f32) -> f32 {
    let (m, e) = reduce(x);
    let t = (m - 1.) / (m + 1.);
    let s = t * t;
    e + t * ((2. * core::f32::consts::LOG2_E) * (1. + s * (1. / 3. + s * (1. / 5. + s * (1. / 7. + s / 9.)))))
}
#[inline(always)]
pub fn wide_log(x: f32) -> f64 {
    let (m, e) = reduce(x);
    let m = f64::from(m);
    let t = (m - 1.) / (m + 1.);
    let s = t * t;
    let mut v = 1. / 19.;
    for i in (0..9).rev() {
        v = 1. / (2 * i + 1) as f64 + s * v;
    }
    f64::from(e) + t * ((2. * core::f64::consts::LOG2_E) * v)
}

#[inline(always)]
fn exponent<const K: u8>(y: f32) -> f32 {
    match K {
        FIX => 0.7,
        QUARTER => 0.25,
        SQUARE => 2.,
        ROOT => 0.5,
        THREE_HALVES => 1.5,
        CUBE => 3.,
        _ => y,
    }
}
#[inline(always)]
fn reference<const K: u8, const T: u8>(x: f32, y: f32) -> f32 {
    let y = exponent::<K>(y);
    if T == STD {
        match K {
            EXP => x.exp2(),
            LOG => x.log2(),
            DB => 10f32.powf(x / 20.),
            PITCH => 2f32.powf(x / 12.),
            _ => x.powf(y),
        }
    } else {
        match K {
            EXP => p::exp2(x),
            LOG => p::log2(x),
            DB => p::powf(10., x / 20.),
            PITCH => p::powf(2., x / 12.),
            _ => p::powf(x, y),
        }
    }
}
// Both power operands can change. The rectangle bounds the internal
// exponent by 120 and makes the block preflight independent of log2.
#[inline(always)]
fn inside<const K: u8>(x: f32, y: f32) -> bool {
    match K {
        EXP => (x >= -126.) & (x <= 127.),
        LOG | QUARTER | ROOT | SQUARE | THREE_HALVES | CUBE => (x >= f32::MIN_POSITIVE) & (x <= f32::MAX),
        DB => (x >= -720.) & (x <= 720.),
        PITCH => (x >= -1440.) & (x <= 1440.),
        _ => (x >= 1. / 1073741824.) & (x <= 1073741824.) & (exponent::<K>(y).abs() <= 4.),
    }
}
#[inline(always)]
fn core_eval<const K: u8, const T: u8>(x: f32, y: f32) -> f32 {
    let y = exponent::<K>(y);
    if K == CUBE {
        return x * (x * x);
    }
    if K == THREE_HALVES {
        return x * p::sqrt(x);
    }
    if K == SQUARE {
        return x * x;
    }
    if K == ROOT {
        return p::sqrt(x);
    }
    if K == QUARTER {
        return p::sqrt(p::sqrt(x));
    }
    if T == FAST {
        match K {
            EXP => fast_exp(x),
            LOG => fast_log(x),
            DB => fast_exp(x * (core::f32::consts::LOG2_10 / 20.)),
            PITCH => fast_exp(x * (1. / 12.)),
            _ => fast_exp(fast_log(x) * y),
        }
    } else {
        match K {
            EXP => wide_exp(x.into()),
            LOG => wide_log(x) as f32,
            DB => wide_exp(f64::from(x) * (core::f64::consts::LOG2_10 / 20.)),
            PITCH => wide_exp(f64::from(x) / 12.),
            _ => wide_exp(wide_log(x) * f64::from(y)),
        }
    }
}
#[inline(always)]
pub fn scalar<const K: u8, const T: u8>(x: f32, y: f32) -> f32 {
    if T < PORT && !inside::<K>(x, y) {
        return match K {
            DB => p::exp2((f64::from(x) * (core::f64::consts::LOG2_10 / 20.)) as f32),
            PITCH => p::exp2(x / 12.),
            FIX if x == 0. => 0.,
            FIX if x.is_infinite() => f32::INFINITY,
            FIX => p::exp2(0.7 * p::log2(x)),
            SQUARE | CUBE => core_eval::<K, T>(x, y),
            ROOT | QUARTER | THREE_HALVES => {
                if x == 0. {
                    0.
                } else {
                    core_eval::<K, T>(x, y)
                }
            }
            _ => reference::<K, PORT>(x, y),
        };
    }
    if T >= PORT {
        return reference::<K, T>(x, y);
    }
    core_eval::<K, T>(x, y)
}

pub fn admissible<const K: u8>(xs: &[f32], ys: &[f32]) -> bool {
    if K == POW {
        xs.iter().zip(ys).fold(true, |ok, (&x, &y)| ok & inside::<K>(x, y))
    } else {
        xs.iter().fold(true, |ok, &x| ok & inside::<K>(x, 0.))
    }
}
// Equal lengths for all changing streams. Leave output untouched on error.
#[inline(never)]
pub fn block<const K: u8, const T: u8>(xs: &[f32], ys: &[f32], out: &mut [f32]) -> bool {
    if xs.len() != out.len() || (K == POW && xs.len() != ys.len()) {
        return false;
    }
    let full = T < PORT && admissible::<K>(xs, ys);
    if full {
        if K == POW {
            for ((o, &x), &y) in out.iter_mut().zip(xs).zip(ys) {
                *o = core_eval::<K, T>(x, y);
            }
        } else {
            for (o, &x) in out.iter_mut().zip(xs) {
                *o = core_eval::<K, T>(x, 0.);
            }
        }
    } else {
        for (i, o) in out.iter_mut().enumerate() {
            *o = scalar::<K, T>(xs[i], if K == POW { ys[i] } else { 0. });
        }
    }
    true
}
