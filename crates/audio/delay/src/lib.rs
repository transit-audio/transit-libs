#![no_std]
#![forbid(unsafe_code)]

//! A single-channel sample history backed by borrowed storage.
//!
//! [`History`] uses every slot in a nonempty mutable slice. Construction,
//! reset, capacity queries, advancing, and individual reads each take
//! constant time and constant auxiliary storage. The library performs
//! no allocation.
//!
//! # Timing
//!
//! Before advancing with input `x[n]`, age `k` denotes `x[n-k]`.
//! Immediately after that advance, age one denotes `x[n]`. Ages range
//! from one through the supplied slice length, inclusive.
//!
//! Samples preceding construction or the most recent reset are positive
//! zero. Reads leave the history unchanged and may occur in any order.
//! The caller determines whether reads precede or follow an advance.
//! A feedback calculation cannot assume that an input which has yet
//! to be advanced is already in the history.
//!
//! # Numerical behavior
//!
//! Integer reads and linear reads with either sign of zero as their
//! fraction preserve every sample bit, including NaN payloads.
//!
//! For an interior fractional read, the newer sample is `a`, the older
//! sample is `b`, and the fractional part is `f`. The evaluation order is
//!
//! 1. Subtract `f` from `1.0` in binary32.
//! 2. Multiply the rounded weight by `a` in binary32.
//! 3. Multiply `f` by `b` separately in binary32.
//! 4. Add the two rounded products in binary32.
//!
//! The caller must provide round-to-nearest with ties to even and
//! gradual underflow. The library uses ordinary native `f32` operations
//! and does not configure the floating-point environment. Interior NaN
//! results are specified by classification only.
//!
//! For finite neighbors whose maximum absolute magnitude `M` is at most
//! half the largest finite binary32 value, the result is finite. Its
//! absolute error from the real weighted sum is at most
//! `4 * 2^-24 * M + 2^-148` in sample amplitude units.
//! Larger magnitudes and nonfinite neighbors follow the same operation
//! order without a finite-result guarantee.
//!
//! There is no guarantee of relative accuracy through cancellation,
//! frequency neutrality, or feedback stability.
//!
//! # Storage
//!
//! Construction and reset establish logical silence without clearing
//! the backing slice. Its physical storage order is unspecified.

mod block;

/// A bounded rejection returned by history construction or reading.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// The supplied storage has no slots.
    EmptyStorage,
    /// The requested age is outside the history, or an interior tap
    /// requires an older neighbor beyond the history.
    InvalidAge,
    /// The fractional part is outside the interval `[0, 1)` or is NaN.
    InvalidFraction,
}

/// A fixed-capacity sample history borrowing one channel's storage.
///
/// The supplied slice length determines the capacity. A new history
/// contains logical positive zero at every valid age.
pub struct History<'a> {
    storage: &'a mut [f32],
    next: usize,
    filled: usize,
}

impl<'a> History<'a> {
    /// Borrows all slots in `storage` and establishes initial silence.
    ///
    /// The existing contents are ignored. Construction takes constant
    /// time regardless of the slice length.
    ///
    /// # Errors
    ///
    /// Returns [`Error::EmptyStorage`] if the slice is empty.
    #[inline]
    pub fn new(storage: &'a mut [f32]) -> Result<Self, Error> {
        if storage.is_empty() {
            return Err(Error::EmptyStorage);
        }

        Ok(Self { storage, next: 0, filled: 0 })
    }

    /// Returns the number of sample slots in constant time.
    ///
    /// This is the supplied slice length and the maximum valid integer
    /// age. It remains unchanged across advances and resets.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.storage.len()
    }

    /// Restarts the history with positive zero at every valid age.
    ///
    /// Capacity and the exclusive storage borrow are retained. Reset
    /// takes constant time and does not clear the backing slice.
    #[inline]
    pub fn reset(&mut self) {
        self.next = 0;
        self.filled = 0;
    }

    /// Stores one sample, making it age one.
    ///
    /// Previous samples become one age older. Only the oldest sample
    /// falls outside the history. Every binary32 bit pattern is accepted.
    #[inline]
    pub fn advance(&mut self, sample: f32) {
        let capacity = self.storage.len();
        self.storage[self.next] = sample;

        self.next = if self.next == capacity - 1 { 0 } else { self.next + 1 };

        if self.filled < capacity {
            self.filled += 1;
        }
    }

    /// Reads the sample at an integer age without changing history.
    ///
    /// The returned sample preserves its exact bits. Ages preceding
    /// the start of the current history return positive zero.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidAge`] if `age` is zero or greater than
    /// the supplied slice length.
    #[inline]
    pub fn read(&self, age: usize) -> Result<f32, Error> {
        self.validate_age(age)?;
        Ok(self.sample(age))
    }

    /// Reads a linear tap at `age` plus `fraction` samples of age.
    ///
    /// The integer and fractional components are supplied separately.
    /// Either sign of zero selects the exact integer sample without
    /// consulting an adjacent sample. An interior fraction interpolates
    /// toward the sample one age older.
    ///
    /// After advancing, age one with an interior fraction represents a
    /// delay below one sample when the history has at least two slots.
    ///
    /// # Errors
    ///
    /// Validation follows this precedence, returning the first applicable
    /// error even when multiple controls are invalid.
    ///
    /// 1. An integer age of zero or greater than capacity returns
    ///    [`Error::InvalidAge`].
    /// 2. A negative nonzero fraction, a fraction at least one, infinity,
    ///    or NaN returns [`Error::InvalidFraction`].
    /// 3. A valid interior fraction at the oldest age returns
    ///    [`Error::InvalidAge`] because the older neighbor is unavailable.
    ///
    /// Either sign of zero is valid at the oldest age.
    /// Rejection leaves the history unchanged.
    #[inline(always)]
    pub fn read_linear(&self, age: usize, fraction: f32) -> Result<f32, Error> {
        self.validate_age(age)?;

        if fraction == 0.0 {
            return Ok(self.sample(age));
        }

        if !(fraction > 0.0 && fraction < 1.0) {
            return Err(Error::InvalidFraction);
        }

        if age == self.storage.len() {
            return Err(Error::InvalidAge);
        }

        let newer = self.sample(age);
        let older = self.sample(age + 1);

        let weight = 1.0_f32 - fraction;
        let first = weight * newer;
        let second = fraction * older;
        Ok(first + second)
    }

    #[inline]
    fn validate_age(&self, age: usize) -> Result<(), Error> {
        if age == 0 || age > self.storage.len() { Err(Error::InvalidAge) } else { Ok(()) }
    }

    #[inline]
    fn sample(&self, age: usize) -> f32 {
        if age > self.filled {
            return 0.0;
        }

        let index = if age <= self.next { self.next - age } else { self.storage.len() - (age - self.next) };

        self.storage[index]
    }
}
