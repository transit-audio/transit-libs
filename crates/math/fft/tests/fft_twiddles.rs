//! Bit compatibility with the per-index twiddle definition at 66c0881.
//! Keep the portable trig backend in common with that definition. Transform
//! accuracy against independent references is tested separately.
use core::f64::consts::{FRAC_PI_4, TAU};
use transit_math_fft::{Complex, twiddles};
use transit_math_portable::f64::{cos, sin};

fn reference(n: usize, k: usize) -> (f64, f64) {
    // Fold about the vertical axis, then use the nearer axis as the
    // origin. On both diagonals the horizontal axis wins the tie.
    let horizontal = k.min(n / 2 - k);
    let vertical = k.abs_diff(n / 4);
    let angle = TAU * horizontal.min(vertical) as f64 / n as f64;
    let (x, y) = if horizontal <= vertical { (cos(angle), sin(angle)) } else { (sin(angle), cos(angle)) };
    (if k > n / 4 { -x } else { x }, y)
}

#[test]
fn every_component_and_reuse_stride() {
    for power in 8..=19 {
        let n = 1_usize << power;
        // Poison both components so an unwritten positive zero also fails.
        let mut wide = vec![Complex::new(f64::NAN, f64::NAN); n / 2];
        let mut narrow = vec![Complex::new(f32::NAN, f32::NAN); n / 2];
        twiddles(&mut wide).unwrap();
        twiddles(&mut narrow).unwrap();

        let check = |index: usize, (x, y): (f64, f64)| {
            let a = wide[index];
            let b = narrow[index];
            assert_eq!((a.re.to_bits(), a.im.to_bits()), (x.to_bits(), y.to_bits()), "f64 N={n} index={index}");
            assert_eq!((b.re.to_bits(), b.im.to_bits()), ((x as f32).to_bits(), (y as f32).to_bits()), "f32 N={n} index={index}");
        };

        check(0, (1.0, 0.0));
        check(n / 4, (0.0, 1.0));
        check(n / 8, (cos(FRAC_PI_4), sin(FRAC_PI_4)));
        check(3 * n / 8, (-cos(FRAC_PI_4), sin(FRAC_PI_4)));

        // Stride one checks every entry. For each smaller transform,
        // recompute its expected values at that transform's own length.
        for smaller_power in 8..=power {
            let size = 1_usize << smaller_power;
            let stride = n / size;
            for k in 0..size / 2 {
                check(k * stride, reference(size, k));
            }
        }
    }
}
