//! One normalized second-order section per audio channel.
//!
//! Choose coefficients and check stability for your sample rate before
//! filtering. Input and output are linear amplitudes without clipping.
//!
//! ```
//! use transit_audio_biquad::{Biquad, Coefficients};
//!
//! let average = Coefficients::new([0.5, 0.5, 0.0], [0.0; 2]).unwrap();
//! let mut channel = Biquad::new(average);
//! assert_eq!(channel.process_sample(1.0), 0.5);
//! assert_eq!(channel.state(), [0.5, 0.0]);
//!
//! // Switching to unity gain retains the previous sample's contribution.
//! let unity = Coefficients::new([1.0, 0.0, 0.0], [0.0; 2]).unwrap();
//! channel.set_coefficients(unity);
//! let mut samples = [0.25, -0.25];
//! channel.process_block(&mut samples);
//! assert_eq!(samples, [0.75, -0.25]);
//! channel.reset();
//! assert_eq!(channel.state(), [0.0; 2]);
//! ```
#![no_std]
#![forbid(unsafe_code)]

/// Finite coefficients with an implicit leading denominator coefficient of one.
#[derive(Clone, Copy, Debug)]
pub struct Coefficients {
    numerator: [f32; 3],
    feedback: [f32; 2],
}

impl Coefficients {
    /// Supply `[b0, b1, b2]` and `[a1, a2]`. The recurrence subtracts the
    /// feedback products. Returns `None` if any coefficient is nonfinite.
    pub fn new(numerator: [f32; 3], feedback: [f32; 2]) -> Option<Self> {
        numerator.into_iter().chain(feedback).all(f32::is_finite).then_some(Self { numerator, feedback })
    }
}

/// Transposed direct form II filter with two memories for a single channel.
#[derive(Debug)]
pub struct Biquad {
    coefficients: Coefficients,
    memory: [f32; 2],
}

fn keep_memory(value: f32) -> bool {
    let magnitude = value.abs();
    magnitude > 1e-25 && magnitude < f32::INFINITY
}

impl Biquad {
    /// Initialize both memories to positive zero.
    pub fn new(coefficients: Coefficients) -> Self {
        Self { coefficients, memory: [0.0; 2] }
    }

    /// Switch coefficients for the next sample while retaining both memories.
    pub fn set_coefficients(&mut self, coefficients: Coefficients) {
        self.coefficients = coefficients;
    }

    /// Clear both memories to positive zero while retaining the coefficients.
    pub fn reset(&mut self) {
        self.memory = [0.0; 2];
    }

    /// Return the first and second memories in that order.
    pub fn state(&self) -> [f32; 2] {
        self.memory
    }

    /// Filter one sample with separate `f32` rounding after each operation.
    ///
    /// A nonfinite output resets both memories and returns positive zero.
    /// Finite output passes unchanged. Each new memory independently becomes
    /// positive zero if nonfinite or at most `1e-25` in magnitude.
    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let [b0, b1, b2] = self.coefficients.numerator;
        let [a1, a2] = self.coefficients.feedback;
        let [first, second] = self.memory;
        let output = b0 * x + first;
        let next_first = (b1 * x - a1 * output) + second;
        let next_second = b2 * x - a2 * output;
        // Select the pair together so the common paths can retain both
        // memories or clear both without masking each feedback value.
        self.memory = match (keep_memory(next_first), keep_memory(next_second)) {
            (true, true) => [next_first, next_second],
            (true, false) => [next_first, 0.0],
            (false, true) => [0.0, next_second],
            (false, false) => [0.0; 2],
        };
        if output.is_finite() {
            output
        } else {
            self.reset();
            0.0
        }
    }

    /// Apply [`Self::process_sample`] in place, in order. An empty slice
    /// leaves the state unchanged.
    pub fn process_block(&mut self, samples: &mut [f32]) {
        for sample in samples {
            *sample = self.process_sample(*sample);
        }
    }
}
