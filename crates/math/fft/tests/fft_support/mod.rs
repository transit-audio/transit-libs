//! Inputs and measures shared by the FFT tests (ADR 0055 slice 2b).
//!
//! Every input comes from an integer generator and an exact scaling (a 24-bit integer divided by 2^23),
//! so it has the same bits on every platform and in both widths, and `tests/data/fft_reference.py`
//! reproduces it exactly.

#![allow(dead_code)]

use transit_math_fft::{self as fft, Complex, Float};

/// Every supported size, 256 through 524,288.
pub fn sizes() -> impl Iterator<Item = usize> {
    (8..=19).map(|b| 1usize << b)
}

/// Transit Libraries preserves Marsaglia (13, 17, 5) inputs for the original FFT pins.
/// Images of individual input bytes under the GF(2) map (I + L^5)(I + R^17)(I + L^13).
/// Bit zero is least significant. Each table entry is the sum of its set bits' columns.
const BYTE_IMAGES: [[u32; 256]; 4] = {
    // The final factor sends a surviving bit to itself and, if in range, five places higher.
    const fn pair(bit: u32) -> u32 {
        (1 << bit) | (32 << bit)
    }

    let mut images = [[0; 256]; 4];
    let mut bit = 0;
    while bit < 32 {
        // Before the final factor the possible paths are 0, -17, +13, and +13 followed by -17.
        // Check intermediate positions too, since a discarded bit cannot return.
        let mut column = pair(bit);
        if bit >= 17 {
            column ^= pair(bit - 17);
        }
        if bit < 19 {
            column ^= pair(bit + 13);
            if bit >= 4 {
                column ^= pair(bit - 4);
            }
        }

        let row = &mut images[(bit / 8) as usize];
        let high = 1 << (bit % 8);
        let mut low = 0;
        while low < high {
            row[high + low] = row[low] ^ column;
            low += 1;
        }
        bit += 1;
    }
    images
};

fn sample_stream<T: Float>(mut seed: u32) -> impl FnMut() -> T {
    move || {
        let [a, b, c, d] = seed.to_le_bytes();
        seed = BYTE_IMAGES[0][a as usize] ^ BYTE_IMAGES[1][b as usize] ^ BYTE_IMAGES[2][c as usize] ^ BYTE_IMAGES[3][d as usize];
        T::from_f64(f64::from(seed >> 8) / 8_388_608.0 - 1.0)
    }
}

pub fn real<T: Float>(seed: u32, n: usize) -> Vec<T> {
    core::iter::repeat_with(sample_stream(seed)).take(n).collect()
}

pub fn cplx<T: Float>(seed: u32, n: usize) -> Vec<Complex<T>> {
    let mut stream = sample_stream(seed);
    (0..n).map(|_| Complex::new(stream(), stream())).collect()
}

/// A twiddle table for every size up to `n`.
pub fn table<T: Float>(n: usize) -> Vec<Complex<T>> {
    let mut t = vec![Complex::default(); fft::twiddle_len(n)];
    fft::twiddles(&mut t).unwrap();
    t
}

/// Unit roundoff of each width (half an ulp of 1).
pub trait Eps: Float + Into<f64> {
    const EPS: f64;
}
impl Eps for f32 {
    const EPS: f64 = f32::EPSILON as f64 / 2.0;
}
impl Eps for f64 {
    const EPS: f64 = f64::EPSILON / 2.0;
}

pub fn c64<T: Eps>(z: Complex<T>) -> (f64, f64) {
    (z.re.into(), z.im.into())
}

/// The largest distance between two complex sequences, over the largest magnitude of `b`, in units of
/// the width's unit roundoff.
pub fn rel_err_eps<T: Eps>(a: &[Complex<T>], b: &[(f64, f64)]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mut num = 0.0f64;
    let mut den = 0.0f64;
    for (x, &(re, im)) in a.iter().zip(b) {
        let (xr, xi) = c64(*x);
        num = num.max((xr - re).hypot(xi - im));
        den = den.max(re.hypot(im));
    }
    num / den / T::EPS
}

pub fn rel_err_eps_real<T: Eps>(a: &[T], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mut num = 0.0f64;
    let mut den = 0.0f64;
    for (&x, &y) in a.iter().zip(b) {
        num = num.max((x.into() - y).abs());
        den = den.max(y.abs());
    }
    num / den / T::EPS
}

pub fn log2(n: usize) -> f64 {
    f64::from(n.trailing_zeros())
}
