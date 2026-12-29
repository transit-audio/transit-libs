//! Individual block decisions and presentation. No logarithms on push.
use super::*;
use core::cmp::Ordering;

// Units of 2^-1074. 2098 bits for finite words, 64 for count,
// 7 for factor, giving 2169 bits, below 34 * 64.
impl Default for Exact {
    fn default() -> Self {
        Self([0; 34])
    }
}
struct Exact([u64; 34]);

impl Exact {
    fn add(&mut self, x: f64, scale: u128) {
        let bits = x.to_bits();
        let e = ((bits >> 52) & 2047) as usize;
        let sig = (bits & ((1 << 52) - 1)) | (u64::from(e != 0) << 52);
        let product = u128::from(sig) * scale;
        let shift = e.saturating_sub(1);
        let mut index = shift / 64;
        let offset = shift % 64;
        let mut word = (product as u64) << offset;
        let mut rest = product >> (64 - offset);
        let mut carry = 0u128;
        while word != 0 || rest != 0 || carry != 0 {
            let sum = self.0[index] as u128 + word as u128 + carry;
            self.0[index] = sum as u64;
            carry = sum >> 64;
            index += 1;
            word = rest as u64;
            rest >>= 64;
        }
    }

    fn compare(&self, other: &Self) -> Ordering {
        for i in (0..34).rev() {
            let cmp = self.0[i].cmp(&other.0[i]);
            if !cmp.is_eq() {
                return cmp;
            }
        }
        Ordering::Equal
    }

    // Long division followed by a single ties-to-even rounding in units
    // of the final ulp. Nonnegative inputs ensure the mean stays finite.
    fn mean(mut self, n: usize) -> f64 {
        let mut rem = 0u128;
        for word in self.0.iter_mut().rev() {
            let num = (rem << 64) | *word as u128;
            *word = (num / n as u128) as u64;
            rem = num % n as u128;
        }
        let mut size = 0;
        for i in (0..34).rev() {
            if self.0[i] != 0 {
                size = 64 * i + 64 - self.0[i].leading_zeros() as usize;
                break;
            }
        }
        let shift = size.saturating_sub(53);
        let mut mantissa = 0u64;
        let mut sticky = rem != 0;
        let mut half = false;
        for i in 0..size {
            let b = (self.0[i / 64] >> (i % 64)) & 1;
            if i >= shift {
                mantissa |= b << (i - shift);
            } else if i + 1 == shift {
                half = b != 0;
            } else {
                sticky |= b != 0;
            }
        }
        let cmp = if shift == 0 {
            (2 * rem).cmp(&(n as u128))
        } else if half {
            sticky.cmp(&false)
        } else {
            Ordering::Less
        };
        let up = cmp.is_gt() || (cmp.is_eq() && mantissa & 1 != 0);
        f64::from_bits(((shift as u64) << 52) + mantissa + u64::from(up))
    }
}

fn sift(a: &mut [f64], mut i: usize) {
    while i < a.len() / 2 {
        let mut child = 2 * i + 1;
        if child + 1 < a.len() && a[child + 1] > a[child] {
            child += 1;
        }
        if a[i] >= a[child] {
            break;
        }
        a.swap(i, child);
        i = child;
    }
}

fn sort(a: &mut [f64]) {
    for i in (0..a.len() / 2).rev() {
        sift(a, i);
    }
    for end in (1..a.len()).rev() {
        a.swap(0, end);
        sift(&mut a[..end], 0);
    }
}

/// Ordered log10 for positive finite inputs, only at presentation.
pub(super) fn log(x: f64) -> f64 {
    debug_assert!(x > 0.0 && x.is_finite());
    let word = x.to_bits();
    let fraction = word & ((1u64 << 52) - 1);
    let biased = (word >> 52) as i32;
    let (bits, mut exponent) = if biased == 0 {
        let shift = fraction.leading_zeros() - 11;
        ((fraction << shift) & ((1u64 << 52) - 1), -1022 - shift as i32)
    } else {
        (fraction, biased - 1023)
    };
    let mut m = f64::from_bits((1023u64 << 52) | bits);
    if m >= 1.5 {
        m *= 0.5;
        exponent += 1;
    }
    let z = (m - 1.) / (m + 1.);
    let square = z * z;
    let seed = 1.0 / 25.0;
    let mut sum = seed;
    for n in (0..12).rev() {
        sum = 1.0 / f64::from(2 * n + 1) + square * sum;
    }
    let unit = f64::from_bits(0x3febcb7b1526e50e);
    let factor = f64::from_bits(0x3fd34413509f79ff);
    f64::from(exponent) * factor + (z * sum) * unit
}

const ABS: u64 = 0x3e7f791ec6e1d5ab;
const FLOOR: u64 = 0x3370000000000000;
fn level(x: f64) -> Level {
    Level { power: Power(x), lufs: Lufs(-0.691 + 10. * log(x)) }
}
pub(super) fn cell(input: Option<(f64, u64)>) -> Reading<Cell> {
    match input {
        None => Reading::Incomplete,
        Some((x, _)) if x.to_bits() < FLOOR => Reading::NoSignal,
        Some((x, end)) => Reading::Value(Cell { level: level(x), end }),
    }
}

fn evaluate<T>(data: &mut [f64], range: bool, make: impl FnOnce(&mut [f64], Exact) -> T) -> Statistic<T> {
    let mut total = Exact::default();
    let mut maximum = 0;
    let mut n = 0;
    for i in 0..data.len() {
        let x = data[i];
        maximum = maximum.max(x.to_bits());
        if x.to_bits() >= ABS {
            total.add(x, 1);
            data[n] = x;
            n += 1;
        }
    }
    let mut sum = Exact::default();
    let mut kept = 0;
    let scale = n as u128 * if range { 100 } else { 10 };
    for i in 0..n {
        let x = data[i];
        let mut scaled = Exact::default();
        scaled.add(x, scale);
        let cmp = scaled.compare(&total);
        if cmp.is_gt() || (range && cmp.is_eq()) {
            if !range {
                sum.add(x, 1)
            }
            data[kept] = x;
            kept += 1;
        }
    }
    let reading = if data.is_empty() {
        Reading::Incomplete
    } else if maximum < FLOOR {
        Reading::NoSignal
    } else if kept == 0 {
        Reading::GatedOut
    } else {
        Reading::Value(make(&mut data[..kept], sum))
    };
    Statistic { candidates: data.len() as u64, absolute: n as u64, kept: kept as u64, reading }
}
pub(super) fn integrated(data: &mut [f64]) -> Statistic<Level> {
    evaluate(data, false, |v, sum| level(sum.mean(v.len())))
}
pub(super) fn range(data: &mut [f64]) -> Statistic<Range> {
    evaluate(data, true, |v, _| {
        sort(v);
        let [a, b] = [10u128, 95].map(|p| (((v.len() - 1) as u128 * p + 50) / 100) as usize);
        Range { low: Power(v[a]), high: Power(v[b]), ranks: [a as u64, b as u64], span: Lu(10. * (log(v[b]) - log(v[a]))) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decision_neighbors() {
        // Adjacent binary64 powers bracketing the mathematical -70 LUFS cut.
        let mut a = [0x3e7f791ec6e1d5aa, 0x3e7f791ec6e1d5ab, 0x3e7f791ec6e1d5ac].map(f64::from_bits);
        assert_eq!(integrated(&mut a.clone()).kept, 2);
        assert_eq!(range(&mut a).kept, 2);
        for (small, k) in [(1f64.next_down(), 1), (1., 1), (1f64.next_up(), 2)] {
            assert_eq!(integrated(&mut [small, 19.]).kept, k);
        }
        for (small, k) in [(1f64.next_down(), 1), (1., 2), (1f64.next_up(), 2)] {
            assert_eq!(range(&mut [small, 199.]).kept, k);
        }
        assert_eq!(integrated(&mut [1., 1f64.next_up()]).reading.value().unwrap().power.get(), 1.);
        assert_eq!(integrated(&mut [f64::MAX; 3]).reading.value().unwrap().power.get(), f64::MAX);
        assert_eq!(range(&mut [1.; 11]).reading.value().unwrap().ranks, [1, 10]);
        // Independent words immediately below, at and above 2^-200.
        for (word, at_or_above_floor) in [(0x336fffffffffffff, false), (0x3370000000000000, true), (0x3370000000000001, true)] {
            let x = f64::from_bits(word);
            assert_eq!(cell(Some((x, 1))).value().is_some(), at_or_above_floor);
            assert_eq!(integrated(&mut [x]).reading, if at_or_above_floor { Reading::GatedOut } else { Reading::NoSignal });
            assert_eq!(range(&mut [x]).reading, if at_or_above_floor { Reading::GatedOut } else { Reading::NoSignal });
        }
    }
    #[test]
    fn rejected_power_cannot_shift_the_relative_gate() {
        // Even adding the rejected power only to the numerator would
        // move the relative cut above the smaller survivor.
        let i = integrated(&mut [1e-8, 1f64.next_up(), 19.]);
        assert_eq!((i.candidates, i.absolute, i.kept), (3, 2, 2));
        let r = range(&mut [1e-8, 1., 199.]);
        assert_eq!((r.candidates, r.absolute, r.kept), (3, 2, 2));
        // Including the rejected entry in the divisor lowers both cuts.
        assert_eq!(integrated(&mut [1e-8, 1., 19.]).kept, 1);
        assert_eq!(range(&mut [1e-8, 1f64.next_down(), 199.]).kept, 1);
    }
}
