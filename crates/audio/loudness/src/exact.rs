//! Individual-block comparison in the energy domain. See ADR 0005.
use super::{Windows, lufs, step_length};

/// Number of f64 slots for a programme, including silent blocks.
/// Invalid sample rates return None. Check the caller's byte budget and
/// convert to usize before allocating.
pub fn required_blocks(hz: u32, frames: u64) -> Option<u64> {
    Some((frames / u64::from(step_length(hz)?)).saturating_sub(3))
}

/// The caller's block storage ran out. Restart the entire measurement.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct CapacityExceeded;

/// Offline gated integrated loudness. Uses the same K-weighted inputs and
/// window rounding as [super::Integrated], with exact gate comparisons on
/// the resulting binary64 block energies instead of bin centers.
///
/// ```
/// use transit_audio_loudness::{ExactIntegrated, required_blocks};
/// assert_eq!(required_blocks(48_000, 19_200), Some(1));
/// let mut blocks = [0.0];
/// let mut meter = ExactIntegrated::new(48_000, [1.0], &mut blocks).unwrap();
/// for _ in 0..19_200 {
///     meter.push(&[1.0]).unwrap();
/// }
/// assert_eq!(meter.finish(), Ok(Some(-0.691)));
/// ```
pub struct ExactIntegrated<'a, const N: usize> {
    windows: Windows<N>,
    storage: &'a mut [f64],
    used: usize,
    exhausted: bool,
}

impl<'a, const N: usize> ExactIntegrated<'a, N> {
    /// Accepts 1–64 channels, 1,000–1,536,000 Hz and finite nonnegative
    /// energy weights. One slot per complete block, even for silence.
    pub fn new(hz: u32, weights: [f32; N], storage: &'a mut [f64]) -> Option<Self> {
        Some(Self { windows: Windows::new(hz, weights)?, storage, used: 0, exhausted: false })
    }

    /// Feed one frame. Nonfinite samples contribute zero. A missing slot
    /// fails this push and all subsequent calls, including finish.
    pub fn push(&mut self, frame: &[f32; N]) -> Result<(), CapacityExceeded> {
        if self.exhausted {
            return Err(CapacityExceeded);
        }
        if let Some(e) = self.windows.push(frame) {
            let Some(slot) = self.storage.get_mut(self.used) else {
                self.exhausted = true;
                return Err(CapacityExceeded);
            };
            *slot = e;
            self.used += 1;
        }
        Ok(())
    }

    /// Count nonfinite inputs including zero-weight lanes, independently
    /// of the ordinary push result. The count describes the offered frame
    /// even when storage is exhausted.
    pub fn push_with_report(&mut self, frame: &[f32; N]) -> (usize, Result<(), CapacityExceeded>) {
        (super::invalid_lanes(frame), self.push(frame))
    }

    /// Scan completed blocks off the audio thread. Discard incomplete
    /// windows. Ok(None) indicates that no block passed the absolute gate.
    pub fn finish(self) -> Result<Option<f32>, CapacityExceeded> {
        if self.exhausted {
            return Err(CapacityExceeded);
        }
        Ok(integrate(&self.storage[..self.used]))
    }
}

// Greatest binary64 below 10^((-70 + 0.691)/10), evaluated with 85
// decimal digits. Its successor is strictly above the real threshold.
const FLOOR: f64 = 1.172_465_304_582_296_4e-7;

fn integrate(blocks: &[f64]) -> Option<f32> {
    let accepted = blocks.iter().copied().filter(|&e| e > FLOOR);
    let mut total = Sum::default();
    let mut count = 0_u64;
    for e in accepted.clone() {
        total.add(e, 1);
        count += 1;
    }
    if count == 0 {
        return None;
    }

    let mut retained = Sum::default();
    let mut survivors = 0_u64;
    for e in accepted {
        let mut scaled = Sum::default();
        scaled.add(e, 10 * u128::from(count));
        if scaled > total {
            retained.add(e, 1);
            survivors += 1;
        }
    }
    // The largest positive block always exceeds one tenth of the mean.
    Some(lufs(retained.energy() / survivors as f64))
}

// Unsigned integer in units of 2^-76, most significant limb first.
// ADR 0005 bounds both comparison operands to 535 bits.
#[derive(Default, PartialEq, Eq, PartialOrd, Ord)]
struct Sum([u64; 9]);

impl Sum {
    fn add(&mut self, energy: f64, factor: u128) {
        let bits = energy.to_bits();
        // Unbiased exponent - 52 + 76. All admitted inputs are normal.
        let shift = (bits >> 52) as usize - 999;
        let mantissa = (bits & ((1 << 52) - 1)) | (1 << 52);
        // 53 significand bits times at most 68 factor bits.
        let mut product = u128::from(mantissa) * factor;
        let mut carry = 0;
        for limb in self.0.iter_mut().rev().skip(shift / 64) {
            let part = u128::from(product as u64) << (shift % 64);
            let sum = u128::from(*limb) + part + carry;
            *limb = sum as u64;
            carry = sum >> 64;
            product >>= 64;
            if product == 0 && carry == 0 {
                return;
            }
        }
        unreachable!("energy exceeds the proved block and count bounds")
    }

    fn energy(&self) -> f64 {
        self.0.iter().fold(0.0, |a, &b| a * (1_u128 << 64) as f64 + b as f64) / (1_u128 << 76) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_gate_straddles_the_real_threshold() {
        // Adjacent words bracketing 10^(-6.9309), computed at 100 decimal digits.
        let below = f64::from_bits(0x3e7f_791e_c6e1_d5aa);
        assert_eq!(FLOOR.to_bits(), below.to_bits());
        assert_eq!(integrate(&[below]), None);
        assert_eq!(integrate(&[below.next_up()]), Some(-70.0));
    }

    #[test]
    fn relative_gate_compares_exact_sums_even_when_the_mean_rounds_to_a_tie() {
        // 10 * 2 * 1 == 1 + 19. A one-bit change of the small word
        // cannot change a rounded total of 20, but changes membership.
        assert_eq!(integrate(&[1., 19.]), Some(lufs(19.)));
        assert_eq!(integrate(&[1_f64.next_down(), 19.]), Some(lufs(19.)));
        assert_eq!(integrate(&[19., 1_f64.next_up()]), Some(lufs(10.)));
        // A tiny third energy must not disappear when the exponent gap
        // exceeds a binary64 significand.
        let x = (1_u128 << 100) as f64;
        assert_eq!(integrate(&[x, 29. * x, 1.]), Some(lufs(29. * x)));
    }

    #[test]
    fn scaling_across_limb_boundaries() {
        let factor = 10 * u128::from(u64::MAX);
        for exponent in -24..=390 {
            let e = f64::from_bits(((exponent + 1023) as u64) << 52).next_up();
            let mut a = Sum::default();
            a.add(e, factor);
            let mut b = Sum::default();
            for _ in 0..10 {
                b.add(e, u128::from(u64::MAX));
            }
            assert!(a == b);
            b.add(FLOOR.next_up(), 1);
            assert!(a < b);
        }
    }
}
