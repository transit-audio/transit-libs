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

#[inline]
fn advance(c: Coefficients, [first, second]: [f32; 2], x: f32) -> (f32, f32, f32) {
    let [b0, b1, b2] = c.numerator;
    let [a1, a2] = c.feedback;
    let output = b0 * x + first;
    (output, (b1 * x - a1 * output) + second, b2 * x - a2 * output)
}

/// Per-block frame counts. Arithmetic and tiny cleanup can coincide.
#[must_use]
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct FilterReport {
    /// Frames with nonfinite input, taking precedence over arithmetic.
    pub input_nonfinite: usize,
    /// Finite input with nonfinite output or new memory.
    pub arithmetic_nonfinite: usize,
    /// Finite output with one or more nonzero tiny memories flushed.
    pub tiny_flush: usize,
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
        let (output, next_first, next_second) = advance(self.coefficients, self.memory, x);
        self.commit(output, next_first, next_second)
    }

    #[inline]
    fn commit(&mut self, output: f32, next_first: f32, next_second: f32) -> f32 {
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
        let mut pending = samples;
        if self.memory == [0.0; 2] {
            // A positive zero leaves a clear section unchanged. Preserve the first other input.
            let Some(first) = pending.iter().position(|x| x.to_bits() != 0) else {
                return;
            };
            pending = &mut pending[first..];
        }
        for sample in pending {
            *sample = self.process_sample(*sample);
        }
    }

    /// Process in order and count frames that triggered cleanup, once
    /// per category. Full resets and exact zeros do not count as tiny flushes.
    ///
    /// ```
    /// use transit_audio_biquad::{Biquad,Coefficients};
    /// let mut filter=Biquad::new(Coefficients::new([1.,0.,0.],[0.;2]).unwrap());
    /// let mut samples=[1.,f32::NAN];
    /// let report=filter.process_block_with_report(&mut samples);
    /// assert_eq!(report.input_nonfinite,1);
    /// assert_eq!(samples,[1.,0.]);
    /// ```
    pub fn process_block_with_report(&mut self, samples: &mut [f32]) -> FilterReport {
        let mut report = FilterReport::default();
        for sample in samples {
            let (y, a, b) = advance(self.coefficients, self.memory, *sample);
            if !sample.is_finite() {
                report.input_nonfinite += 1;
            } else {
                report.arithmetic_nonfinite += usize::from(!y.is_finite() || !a.is_finite() || !b.is_finite());
                let tiny = |v: f32| v != 0. && v.abs() <= 1e-25;
                report.tiny_flush += usize::from(y.is_finite() && (tiny(a) || tiny(b)));
            }
            *sample = self.commit(y, a, b);
        }
        report
    }

    /// Filter equal-length planar channels in place, one independent filter per channel.
    /// Returns false without modifying samples or filters if counts or lengths differ.
    /// Empty matching inputs succeed. State is shared with the single-channel methods.
    ///
    /// ```
    /// use transit_audio_biquad::{Biquad, Coefficients};
    /// let c = Coefficients::new([0.5, 0.5, 0.0], [0.0; 2]).unwrap();
    /// let mut filters = [c; 4].map(Biquad::new);
    /// let mut audio = [[1.0, 0.0]; 4];
    /// let mut planes = audio.each_mut().map(|p| p.as_mut_slice());
    /// assert!(Biquad::process_planar(&mut filters, &mut planes));
    /// assert_eq!(audio, [[0.5, 0.5]; 4]);
    /// ```
    #[must_use]
    pub fn process_planar(filters: &mut [Self], channels: &mut [&mut [f32]]) -> bool {
        if filters.len() != channels.len() {
            return false;
        }
        if let Some((first, rest)) = channels.split_first()
            && rest.iter().any(|channel| channel.len() != first.len())
        {
            return false;
        }
        let (groups, remaining) = filters.as_chunks_mut::<4>();
        let (planes, tail) = channels.as_chunks_mut::<4>();
        for (group, block) in groups.iter_mut().zip(planes) {
            Self::process_four(group, block);
        }
        for (filter, channel) in remaining.iter_mut().zip(tail) {
            filter.process_block(channel);
        }
        true
    }

    fn process_four(filters: &mut [Self; 4], block: &mut [&mut [f32]; 4]) {
        // Preserve ringing tails and let the recurrence normalize negative zero.
        if filters.iter().all(|f| f.memory == [0.0; 2]) && block.iter().all(|plane| plane.iter().all(|x| x.to_bits() == 0)) {
            return;
        }
        let [a, b, c, d] = block;
        let coefficients = filters.each_ref().map(|f| f.coefficients);
        let first = filters.each_ref().map(|f| f.memory[0]);
        let second = filters.each_ref().map(|f| f.memory[1]);
        let [first, second] = Self::run_four([a, b, c, d], coefficients, [first, second]);
        for i in 0..4 {
            filters[i].memory = [first[i], second[i]];
        }
    }

    // Keeping setup outside this loop also permits vectorization on Rust 1.90.
    #[inline(never)]
    fn run_four([a, b, c, d]: [&mut [f32]; 4], coefficients: [Coefficients; 4], [mut first, mut second]: [[f32; 4]; 2]) -> [[f32; 4]; 2] {
        for (((p, q), r), s) in a.iter_mut().zip(b.iter_mut()).zip(c.iter_mut()).zip(d.iter_mut()) {
            let mut frame = [*p, *q, *r, *s];
            for i in 0..4 {
                let (out, left, right) = advance(coefficients[i], [first[i], second[i]], frame[i]);
                // Nonfinite output poisons both feedback products even for
                // zero feedback, so cleaning both memories also resets them.
                first[i] = if keep_memory(left) { left } else { 0.0 };
                second[i] = if keep_memory(right) { right } else { 0.0 };
                frame[i] = if out.is_finite() { out } else { 0.0 };
            }
            [*p, *q, *r, *s] = frame;
        }
        [first, second]
    }
}
