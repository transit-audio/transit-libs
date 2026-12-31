// Exact comparisons in units of 2^-298.
// The oracle uses no floating-point arithmetic on sample values.

use core::cmp::Ordering;

const LIMBS: usize = 8;
const MAGNITUDE_MASK: u32 = 0x7fff_ffff;
const HALF_MAX_BITS: u32 = 0x7eff_ffff;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Natural([u64; LIMBS]);

impl Natural {
    fn zero() -> Self {
        Self([0; LIMBS])
    }

    fn compare(&self, other: &Self) -> Ordering {
        for index in (0..LIMBS).rev() {
            let order = self.0[index].cmp(&other.0[index]);
            if order != Ordering::Equal {
                return order;
            }
        }
        Ordering::Equal
    }

    fn add_word(&mut self, mut index: usize, mut value: u64) {
        while value != 0 {
            assert!(index < LIMBS, "exact accumulator overflow");
            let (sum, carry) = self.0[index].overflowing_add(value);
            self.0[index] = sum;
            value = u64::from(carry);
            index += 1;
        }
    }

    fn add_shifted(&mut self, coefficient: u64, shift: usize) {
        if coefficient == 0 {
            return;
        }

        let index = shift / 64;
        let remainder = shift % 64;
        self.add_word(index, coefficient << remainder);

        if remainder != 0 {
            self.add_word(index + 1, coefficient >> (64 - remainder));
        }
    }

    fn add(&mut self, other: &Self) {
        for (index, &word) in other.0.iter().enumerate() {
            self.add_word(index, word);
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Dyadic {
    negative: bool,
    coefficient: u64,
    shift: usize,
}

impl Dyadic {
    // value = signed coefficient * 2^shift * 2^-149
    fn decode(bits: u32) -> Self {
        let exponent = (bits >> 23) & 0xff;
        let fraction = bits & 0x007f_ffff;

        assert!(exponent < 255);

        let (coefficient, shift) = if exponent == 0 { (fraction as u64, 0) } else { (((1 << 23) | fraction) as u64, (exponent - 1) as usize) };

        Self { negative: bits >> 31 != 0, coefficient, shift }
    }
}

#[derive(Debug)]
struct Difference {
    positive: Natural,
    negative: Natural,
}

impl Difference {
    fn new() -> Self {
        Self { positive: Natural::zero(), negative: Natural::zero() }
    }

    fn term(&mut self, negative: bool, coefficient: u64, shift: usize) {
        if negative {
            self.negative.add_shifted(coefficient, shift);
        } else {
            self.positive.add_shifted(coefficient, shift);
        }
    }

    fn sample(&mut self, value: Dyadic, subtract: bool) {
        self.term(value.negative ^ subtract, value.coefficient, value.shift + 149);
    }

    fn product(&mut self, left: Dyadic, right: Dyadic, subtract: bool) {
        self.term(left.negative ^ right.negative ^ subtract, left.coefficient * right.coefficient, left.shift + right.shift);
    }

    fn within(&self, bound: Natural) -> bool {
        let mut positive_limit = self.positive;
        positive_limit.add(&bound);

        let mut negative_limit = self.negative;
        negative_limit.add(&bound);

        self.positive.compare(&negative_limit) != Ordering::Greater && self.negative.compare(&positive_limit) != Ordering::Greater
    }
}

pub fn applies(a: f32, b: f32) -> bool {
    (a.to_bits() & MAGNITUDE_MASK) <= HALF_MAX_BITS && (b.to_bits() & MAGNITUDE_MASK) <= HALF_MAX_BITS
}

pub fn within_bound(a: f32, b: f32, fraction: f32, result: f32) -> bool {
    assert!(applies(a, b));

    let fraction_bits = fraction.to_bits();
    assert!((1..0x3f80_0000).contains(&fraction_bits));

    let result_bits = result.to_bits();
    if result_bits & MAGNITUDE_MASK >= 0x7f80_0000 {
        return false;
    }

    let a_bits = a.to_bits();
    let b_bits = b.to_bits();

    let magnitude_bits = (a_bits & MAGNITUDE_MASK).max(b_bits & MAGNITUDE_MASK);
    let magnitude = Dyadic::decode(magnitude_bits);
    let a = Dyadic::decode(a_bits);
    let b = Dyadic::decode(b_bits);
    let f = Dyadic::decode(fraction_bits);
    let y = Dyadic::decode(result_bits);

    // y - ((1-f)*a + f*b) = y - a + f*a - f*b.
    let mut difference = Difference::new();
    difference.sample(y, false);
    difference.sample(a, true);
    difference.product(f, a, false);
    difference.product(f, b, true);

    // M*2^-22 + 2^-148, scaled by 2^298.
    let mut bound = Natural::zero();
    bound.add_shifted(magnitude.coefficient, magnitude.shift + 127);
    bound.add_shifted(1, 150);

    difference.within(bound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifted_addition_crosses_limbs_and_propagates_carry() {
        let mut value = Natural::zero();
        value.add_shifted(u64::MAX, 0);
        value.add_shifted(u64::MAX, 64);
        value.add_shifted(1, 0);

        assert_eq!(value.0, [0, 0, 1, 0, 0, 0, 0, 0]);

        let mut split = Natural::zero();
        split.add_shifted(3, 63);
        assert_eq!(split.0, [1_u64 << 63, 1, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn comparison_uses_most_significant_limb_first() {
        let mut lower = Natural::zero();
        let mut higher = Natural::zero();

        lower.add_shifted(u64::MAX, 0);
        higher.add_shifted(1, 64);

        assert_eq!(lower.compare(&higher), Ordering::Less);
        assert_eq!(higher.compare(&lower), Ordering::Greater);
        assert_eq!(higher.compare(&higher), Ordering::Equal);
    }

    #[test]
    fn decoding_covers_subnormal_normal_and_high_exponents() {
        let tiny = Dyadic::decode(1);
        assert_eq!(tiny.coefficient, 1);
        assert_eq!(tiny.shift, 0);

        let minimum_normal = Dyadic::decode(0x0080_0000);
        assert_eq!(minimum_normal.coefficient, 1 << 23);
        assert_eq!(minimum_normal.shift, 0);

        let one = Dyadic::decode(0x3f80_0000);
        assert_eq!(one.coefficient, 1 << 23);
        assert_eq!(one.shift, 126);

        let large = Dyadic::decode(0xfeff_ffff);
        assert!(large.negative);
        assert_eq!(large.coefficient, 0x00ff_ffff);
        assert_eq!(large.shift, 252);
    }

    #[test]
    fn zero_target_accepts_exact_absolute_floor() {
        let zero = f32::from_bits(0);
        let f = f32::from_bits(0x3f00_0000);

        for bits in [0, 0x8000_0000, 1, 0x8000_0001, 2, 0x8000_0002] {
            assert!(within_bound(zero, zero, f, f32::from_bits(bits)));
        }

        for bits in [3, 0x8000_0003, 0x7f80_0000, 0x7fc0_0001] {
            assert!(!within_bound(zero, zero, f, f32::from_bits(bits)));
        }
    }

    #[test]
    fn unit_target_distinguishes_two_and_three_upward_ulps() {
        let f = f32::from_bits(0x3f00_0000);
        let one = f32::from_bits(0x3f80_0000);

        assert!(within_bound(one, one, f, f32::from_bits(0x3f80_0002)));
        assert!(!within_bound(one, one, f, f32::from_bits(0x3f80_0003)));
        assert!(within_bound(one, one, f, f32::from_bits(0x3f7f_fffc)));
        assert!(!within_bound(one, one, f, f32::from_bits(0x3f7f_fffb)));
    }

    #[test]
    fn exact_cancellation_checks_both_error_directions() {
        let a = f32::from_bits(0x3f80_0000);
        let b = f32::from_bits(0xbf80_0000);
        let f = f32::from_bits(0x3f00_0000);

        for bits in [0, 0x8000_0000, 0x3480_0000, 0xb480_0000] {
            assert!(within_bound(a, b, f, f32::from_bits(bits)));
        }

        for bits in [0x3480_0001, 0xb480_0001] {
            assert!(!within_bound(a, b, f, f32::from_bits(bits)));
        }
    }

    #[test]
    fn non_dyadic_in_sample_units_target_retains_half_unit() {
        let tiny = f32::from_bits(1);
        let f = f32::from_bits(0x3f00_0000);

        assert!(within_bound(tiny, 0.0, f, f32::from_bits(2)));
        assert!(!within_bound(tiny, 0.0, f, f32::from_bits(3)));
        assert!(within_bound(tiny, 0.0, f, f32::from_bits(0x8000_0001)));
        assert!(!within_bound(tiny, 0.0, f, f32::from_bits(0x8000_0002)));
    }

    #[test]
    fn domain_is_inclusive_at_half_maximum() {
        let endpoint = f32::from_bits(0x7eff_ffff);
        let negative_endpoint = f32::from_bits(0xfeff_ffff);
        let outside = f32::from_bits(0x7f00_0000);

        assert!(applies(endpoint, negative_endpoint));
        assert!(!applies(outside, 0.0));
        assert!(!applies(0.0, f32::INFINITY));
        assert!(!applies(f32::NAN, 0.0));

        assert!(within_bound(endpoint, endpoint, 0.5, endpoint));
        assert!(within_bound(endpoint, negative_endpoint, 0.5, 0.0));
        assert!(!within_bound(endpoint, negative_endpoint, 0.5, endpoint));
    }

    #[test]
    fn extreme_exponent_separation_preserves_low_terms() {
        let endpoint = f32::from_bits(0x7eff_ffff);
        let tiny = f32::from_bits(1);
        let fraction = f32::from_bits(1);

        assert!(within_bound(endpoint, tiny, fraction, endpoint));
        assert!(within_bound(tiny, endpoint, fraction, 0.0));
        assert!(!within_bound(tiny, endpoint, fraction, endpoint));
    }
}
