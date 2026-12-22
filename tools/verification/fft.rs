//! Compare a single-stage reference traversal with the selected FFT candidate.
#![forbid(unsafe_code)]
use std::{hint::black_box, time::Instant};

fn summary(mut a: [f64; 7]) -> String {
    a.sort_by(f64::total_cmp);
    let mut deviations = a.map(|v| (v - a[3]).abs());
    deviations.sort_by(f64::total_cmp);
    format!("{:.3}/{:.3}/{:.3}", a[0], a[3], deviations[3])
}

fn paired(label: &str, n: usize, mut base: impl FnMut() -> Vec<u64>, mut candidate: impl FnMut() -> Vec<u64>) {
    let a = base();
    let b = candidate();
    assert_eq!(a.len(), b.len());
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert_eq!(*x, y, "{label} first differing scalar {i}");
    }
    let reps = (65_536 / n).max(1);
    let mut samples = [[0.; 7]; 2];
    for round in 0..8 {
        for mode in [round % 2, 1 - round % 2] {
            let run: &mut dyn FnMut() -> Vec<u64> = if mode == 0 { &mut base } else { &mut candidate };
            let t = Instant::now();
            for _ in 0..reps {
                black_box(run());
            }
            let us = t.elapsed().as_secs_f64() * 1e6 / reps as f64;
            if round > 0 {
                samples[mode][round - 1] = us;
            }
        }
    }
    let ratios = std::array::from_fn(|i| samples[1][i] / samples[0][i]);
    println!("{label} {} {} {}", summary(samples[0]), summary(samples[1]), summary(ratios));
}

macro_rules! workload {
    ($lib:ident, $ty:ty, $n:expr, $big:expr, $op:ident) => {{
        use $lib::{Complex, forward, forward_real, inverse, inverse_real, twiddles};
        let n = $n;
        let mut table = vec![Complex::<$ty>::default(); $big / 2];
        twiddles(&mut table).unwrap();
        let signal = |i: usize| {
            let state = (i as u32).wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state ^ state.rotate_left(13)) as i32 as $ty / 2_147_483_648.0
        };
        let input: Vec<_> = (0..n).map(signal).collect();
        let original: Vec<_> = (0..n).map(|i| Complex::new(input[i], signal(i + 31))).collect();
        let mut data = original.clone();
        let mut bins = vec![Complex::default(); n / 2 + 1];
        let mut output = vec![0.; n];
        let mut scratch = vec![Complex::default(); n / 2];
        forward_real(&table, &input, &mut bins).unwrap();
        let mut first = true;
        move || {
            let result = match $op {
                Mode::Forward | Mode::Inverse => {
                    data.copy_from_slice(&original);
                    if $op == Mode::Forward {
                        forward(&table, &mut data).unwrap()
                    } else {
                        inverse(&table, &mut data).unwrap()
                    }
                    &data
                }
                Mode::Real => {
                    forward_real(&table, &input, &mut bins).unwrap();
                    &bins
                }
                Mode::RealInverse => {
                    inverse_real(&table, &bins, &mut output, &mut scratch).unwrap();
                    black_box(&output);
                    if std::mem::take(&mut first) {
                        return output.iter().map(|v| v.to_bits() as u64).collect();
                    }
                    return Vec::new();
                }
            };
            black_box(result);
            if std::mem::take(&mut first) { result.iter().flat_map(|v| [v.re.to_bits() as u64, v.im.to_bits() as u64]).collect() } else { Vec::new() }
        }
    }};
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    Forward,
    Inverse,
    Real,
    RealInverse,
}
fn main() {
    println!("us per transform and paired ratio: min/median/MAD, base candidate candidate/base");
    for shift in 8..=19 {
        let n = 1usize << shift;
        for big in [n, 2 * n, 4 * n].into_iter().filter(|&v| v <= 524_288) {
            for op in [Mode::Forward, Mode::Inverse, Mode::Real, Mode::RealInverse] {
                macro_rules! compare {
                    ($ty:ty) => {
                        paired(
                            &format!("{} {n} {big} {op:?}", stringify!($ty)),
                            n,
                            workload!(base, $ty, n, big, op),
                            workload!(candidate, $ty, n, big, op),
                        )
                    };
                }
                compare!(f32);
                compare!(f64);
            }
        }
    }
}
