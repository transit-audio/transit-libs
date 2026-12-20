//! Smooth a scalar control once per audio frame.
//!
//! Choose a decay coefficient for the frame rate and share each step across
//! channels. Values and targets use the same caller-defined units without clipping.
//!
//! ```
//! use transit_audio_smoothing::Smoother;
//!
//! let mut gain = Smoother::new(0.0, 0.5).unwrap();
//! assert!(gain.is_settled());
//! assert!(gain.set_target(1.0));
//! assert_eq!(gain.step(), 0.5);
//! assert_eq!(gain.step(), 0.75);
//! assert_eq!(gain.value(), 0.75);
//! assert!(gain.set_coefficient(0.25));
//! assert_eq!(gain.coefficient(), 0.25);
//! gain.snap();
//! assert_eq!(gain.value(), gain.target());
//! ```
#![no_std]
#![forbid(unsafe_code)]

/// A one-pole control with a finite settling rule.
#[derive(Debug)]
pub struct Smoother {
    value: f32,
    target: f32,
    coefficient: f32,
}

fn valid_decay(coefficient: f32) -> bool {
    (0.0..1.0).contains(&coefficient)
}

impl Smoother {
    /// Start settled at a finite value. The coefficient must be in `[0, 1)`,
    /// including either sign of zero. Returns `None` for invalid inputs.
    pub fn new(value: f32, coefficient: f32) -> Option<Self> {
        (value.is_finite() && valid_decay(coefficient)).then_some(Self { value, target: value, coefficient })
    }

    /// Current value without advancing time.
    pub fn value(&self) -> f32 {
        self.value
    }

    /// Destination of the current transition.
    pub fn target(&self) -> f32 {
        self.target
    }

    /// Fraction of the residual retained per frame before settling.
    pub fn coefficient(&self) -> f32 {
        self.coefficient
    }

    /// Whether the current value equals the target, treating both zeros as equal.
    pub fn is_settled(&self) -> bool {
        self.value == self.target
    }

    /// Retarget without stepping. Returns false without changing state if
    /// the target or the difference from the current value is nonfinite.
    pub fn set_target(&mut self, target: f32) -> bool {
        if !target.is_finite() || !(self.value - target).is_finite() {
            return false;
        }
        self.target = target;
        true
    }

    /// Change decay without stepping. Returns false without changing state
    /// for coefficients outside `[0, 1)` or NaN.
    pub fn set_coefficient(&mut self, coefficient: f32) -> bool {
        if !valid_decay(coefficient) {
            return false;
        }
        self.coefficient = coefficient;
        true
    }

    /// Copy the target immediately, including the sign of zero.
    pub fn snap(&mut self) {
        self.value = self.target;
    }

    /// Advance one frame and return the new value. Equal values retain their
    /// current bits. Otherwise zero decay reaches the target in one step.
    ///
    /// Subtraction, scaling and addition each round to `f32`. A result equal
    /// to the previous value or within `1e-6 * (1 + abs(target))` of the
    /// target lands exactly on target.
    pub fn step(&mut self) -> f32 {
        if self.is_settled() {
            return self.value;
        }
        if self.coefficient == 0.0 {
            self.snap();
        } else {
            let residual = self.value - self.target;
            let candidate = residual * self.coefficient + self.target;
            let tolerance = 1e-6 * (1.0 + self.target.abs());
            if candidate == self.value || (candidate - self.target).abs() <= tolerance {
                self.snap();
            } else {
                self.value = candidate;
            }
        }
        self.value
    }
}
