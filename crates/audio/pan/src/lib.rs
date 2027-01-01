#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![doc = include_str!("../README.md")]

mod layout;
mod matrix;

pub use layout::{Layout, Speaker};
pub use matrix::{Headroom, MAX_CHANNELS, Matrix};
use transit_math_portable::f64 as math;

const H: f32 = core::f32::consts::FRAC_1_SQRT_2;

/// Positive attenuation of each channel at the center position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attenuation {
    /// 3 dB below unity.
    Db3,
    /// 4.5 dB below unity.
    Db4_5,
    /// 6 dB below unity.
    Db6,
}

/// Exact-center point law. Positive positions favor the right channel.
/// NaNs select center and overshoots clamp. Each center gain is the nearest
/// binary32 to the specified amplitude. Summed power can vary with position.
/// Interior gains can differ by one binary32 step from correct rounding.
#[must_use]
pub fn exact_center(position: f32, attenuation: Attenuation) -> (f32, f32) {
    // Nearest binary64 to A/(10 log10 2), nearest binary32 to 10^(-A/20).
    let (e, center) = match attenuation {
        Attenuation::Db3 => (0.9965784284662087, 0x3f353bef),
        Attenuation::Db4_5 => (1.494867642699313, 0x3f187d50),
        Attenuation::Db6 => (1.9931568569324174, 0x3f004dce),
    };
    stereo(position, f32::from_bits(center), |m| {
        let angle = (1.0 - f64::from(m)) * core::f64::consts::FRAC_PI_4;
        (math::pow(math::cos(angle), e) as f32, math::pow(math::sin(angle), e) as f32)
    })
}

fn stereo(p: f32, center: f32, gains: impl FnOnce(f32) -> (f32, f32)) -> (f32, f32) {
    if p.is_nan() || p == 0.0 {
        return (center, center);
    }
    let (near, far) = if p.abs() >= 1.0 { (1.0, 0.0) } else { gains(p.abs()) };
    if p < 0.0 { (near, far) } else { (far, near) }
}

/// Left and right amplitude gains for a stereo point. Positive is right.
/// Clamp at ±1. NaNs select the equal-power center.
/// Interior gains can differ by one binary32 step from correct rounding.
#[must_use]
pub fn constant_power(position: f32) -> (f32, f32) {
    stereo(position, H, |m| {
        let angle = (1.0 - f64::from(m)) * core::f64::consts::FRAC_PI_4;
        (math::cos(angle) as f32, math::sin(angle) as f32)
    })
}

/// Unity on the near side, linear attenuation on the far side.
/// Clamp at ±1. NaNs select unity on both sides.
#[must_use]
pub fn balance(position: f32) -> (f32, f32) {
    stereo(position, 1.0, |m| (1.0, 1.0 - m))
}
