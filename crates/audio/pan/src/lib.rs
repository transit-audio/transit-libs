#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

mod layout;
mod matrix;

pub use layout::{Layout, Speaker};
pub use matrix::{Matrix, PendingSurround};
use transit_math_portable::f64 as math;

const H: f32 = core::f32::consts::FRAC_1_SQRT_2;

fn stereo(p: f32, center: f32, gains: impl FnOnce(f32) -> (f32, f32)) -> (f32, f32) {
    if p.is_nan() || p == 0.0 {
        return (center, center);
    }
    let (near, far) = if p.abs() >= 1.0 { (1.0, 0.0) } else { gains(p.abs()) };
    if p < 0.0 { (near, far) } else { (far, near) }
}

/// Left and right amplitude gains for a stereo point. Positive is right.
/// Clamp at ±1. NaNs select the equal-power center.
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
