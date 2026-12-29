#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

pub mod consts;

use transit_math_portable::f64 as math;

/// Silence threshold in decibels and lower bound of [`gain_to_db`].
pub const MIN_DB: f32 = -144.0;
/// Highest level accepted without clipping by [`db_to_gain`].
pub const MAX_DB: f32 = 200.0;

/// Convert decibels to amplitude, saturating at [`MAX_DB`].
/// NaN and levels at or below [`MIN_DB`] produce positive zero.
#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    if db > MIN_DB { amplitude(f64::from(db.min(MAX_DB))) as f32 } else { 0.0 }
}

// Both input precisions make their own range decisions before this shared step.
#[inline]
fn amplitude(level: f64) -> f64 {
    math::exp2(level * consts::DB_TO_LOG2_F64)
}

/// Convert a control level to amplitude, retaining the double-precision approximation.
/// NaN and levels at or below [`MIN_DB`] produce positive zero.
/// Above that threshold the level is limited to `cap_db` before exponentiation.
/// Use [checked_cap] at setup. A NaN cap leaves the level uncapped. A finite cap above 200 dB is applied as given.
/// Invalid caps can produce infinity.
/// Qualified caps are +12, +24 and +48 dB.
#[inline]
pub fn db_to_gain_f64_unrounded(db: f64, cap_db: f64) -> f64 {
    if db > f64::from(MIN_DB) { amplitude(db.min(cap_db)) } else { 0.0 }
}

/// Like [`db_to_gain_f64_unrounded`], with a single narrowing step at the output.
/// At +12, +24 and +48 dB caps the result is non-decreasing in the input level
/// and faithfully rounded above silence. For a non-NaN `f32` level widened to
/// `f64`, the bits equal [`db_to_gain`] applied to that level capped in `f32`.
/// NaN gives positive zero in both APIs when passed directly.
#[inline]
pub fn db_to_gain_f64(db: f64, cap_db: f64) -> f32 {
    db_to_gain_f64_unrounded(db, cap_db) as f32
}

/// Convert amplitude magnitude to decibels, with a floor of [`MIN_DB`].
/// Zero and NaN return the floor. Both infinities return [`f32::MAX`].
#[inline]
pub fn gain_to_db(gain: f32) -> f32 {
    let magnitude = gain.abs();
    // Positive finite magnitudes occupy one contiguous range of bit patterns.
    if (1..f32::INFINITY.to_bits()).contains(&magnitude.to_bits()) {
        let db = (math::log2(f64::from(magnitude)) * consts::LOG2_TO_DB_F64) as f32;
        if db < MIN_DB { MIN_DB } else { db }
    } else if magnitude == f32::INFINITY {
        f32::MAX
    } else {
        MIN_DB
    }
}

/// Return (left, right) amplitudes for a position from -1 to +1.
/// Positions outside the interval select the nearest end. NaN selects center.
/// Use 0 dB for linear balance or -3, -4.5 or -6 dB for a shaped pan law.
/// The shaped law raises the nonnegative cosine (left) and sine (right)
/// of `(position + 1) * π/4` to `center_db / -3.0103` in double precision.
/// Use [checked_pan_law] at setup. Other laws evaluate the same formula and may yield nonfinite gains.
/// Both hard ends are exact. Round each interior gain to `f32` once.
pub fn pan_gains(pan: f32, center_db: f32) -> (f32, f32) {
    let position = if pan.is_nan() { 0.0 } else { pan };
    if position <= -1.0 {
        return (1.0, 0.0);
    }
    if position >= 1.0 {
        return (0.0, 1.0);
    }
    if center_db == 0.0 {
        return (1.0 - position.max(0.0), 1.0 + position.min(0.0));
    }

    let angle = (f64::from(position) + 1.0) * core::f64::consts::FRAC_PI_4;
    // The decimal calibration is part of the pan law.
    let exponent = f64::from(center_db) / -3.0103;
    let shape = |component: f64| math::pow(component.max(0.0), exponent) as f32;
    (shape(math::cos(angle)), shape(math::sin(angle)))
}

/// Validate the numerical cap at setup. This does not qualify additional caps for faithful rounding.
#[must_use]
pub fn checked_cap(cap_db: f64) -> Option<f64> {
    (cap_db.is_finite() && cap_db <= f64::from(MAX_DB)).then_some(cap_db)
}

/// Validate a documented center level in dB at setup.
#[must_use]
pub fn checked_pan_law(center_db: f32) -> Option<f32> {
    matches!(center_db, 0.0 | -3.0 | -4.5 | -6.0).then_some(center_db)
}

/// Accept finite normalized pan positions unchanged, including negative zero.
/// Raw [pan_gains] can otherwise turn a malformed position into a valid setting.
#[must_use]
pub fn checked_pan_position(position: f32) -> Option<f32> {
    (-1.0..=1.0).contains(&position).then_some(position)
}

/// Accept a finite control level in dB unchanged. Check the cap separately.
/// Silent and above-cap levels remain valid. Handle mute sentinels before this call.
#[must_use]
pub fn checked_level_db(db: f64) -> Option<f64> {
    db.is_finite().then_some(db)
}
