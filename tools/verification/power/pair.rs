//! Cost of two independent streams. No detector, smoothing or feedback.
use super::*;
use transit_math_portable::f32 as p;
const FLOOR: f32 = -144.;
const SCALE: f32 = 20. * core::f32::consts::LOG10_2;
const PACKED: u8 = 4;

#[inline(always)]
fn approx_level(x: f32) -> f32 {
    (fast_log(x.max(f32::MIN_POSITIVE)) * SCALE).max(FLOOR)
}
#[inline(always)]
fn approx_gain(db: f32) -> f32 {
    if db > FLOOR { fast_exp(db.min(200.) * (core::f32::consts::LOG2_10 / 20.)) } else { 0. }
}
#[inline(always)]
fn evaluate<const T: u8>(x: f32, d: f32) -> (f32, f32) {
    // Finite, nonnegative magnitudes. The two dB inputs are unrelated.
    if T == FAST {
        return (approx_level(x), approx_gain(d));
    }
    let level = match T {
        STD => 20. * x.log10(),
        PORT => 20. * p::log10(x),
        _ => (wide_log(x.max(f32::MIN_POSITIVE)) * (20. * core::f64::consts::LOG10_2)) as f32,
    };
    let gain = if d > FLOOR {
        let a = d.min(200.);
        match T {
            STD => 10f32.powf(a / 20.),
            PORT => p::powf(10., a / 20.),
            _ => wide_exp(a as f64 * (core::f64::consts::LOG2_10 / 20.)),
        }
    } else {
        0.
    };
    (level.max(FLOOR), gain)
}
#[inline(never)]
fn single<const T: u8>(x: f32, d: f32) -> (f32, f32) {
    evaluate::<T>(x, d)
}
#[inline(never)]
fn batch<const T: u8>(x: &[f32], d: &[f32], levels: &mut [f32], gains: &mut [f32], scratch: &mut [f32]) -> usize {
    if T == PACKED {
        for (s, &a) in scratch.iter_mut().zip(x) {
            *s = a.max(f32::MIN_POSITIVE);
        }
        let n = lanes::dispatch::<LOG>(scratch, &[], levels).unwrap();
        for l in levels {
            *l = (*l * SCALE).max(FLOOR);
        }
        for (s, &a) in scratch.iter_mut().zip(d) {
            *s = a.clamp(FLOOR, 200.);
        }
        let m = lanes::dispatch::<DB>(scratch, &[], gains).unwrap();
        for (g, &a) in gains.iter_mut().zip(d) {
            if a <= FLOOR {
                *g = 0.;
            }
        }
        return n + m;
    }
    for ((l, g), (&a, &b)) in levels.iter_mut().zip(gains).zip(x.iter().zip(d)) {
        (*l, *g) = evaluate::<T>(a, b);
    }
    0
}
fn inputs(set: usize) -> ([f32; N], [f32; N]) {
    let mut x = [0.; N];
    let mut d = [0.; N];
    for i in 0..N {
        let (a, b) = fixture::<POW>(i);
        x[i] = a * a;
        d[i] = -20. * b;
        match set {
            1 => match i % 8 {
                0 => x[i] = 0.,
                1 => x[i] = f32::from_bits(i as u32),
                2 => x[i] = 0.,
                _ => {}
            },
            2 => {
                x[i] = 0.;
                d[i] = 0.;
            }
            3 => {
                x[i] = match i {
                    0 => f32::MAX,
                    1 => f32::MIN_POSITIVE,
                    2 => f32::from_bits(1),
                    3 => -0.,
                    4 => 1.,
                    5 => 1e30,
                    _ => f32::from_bits(6.309573e-8f32.to_bits() + i as u32 - 256),
                };
                d[i] = match i {
                    0 => f32::MIN,
                    1 => f32::MAX,
                    2 => 200.,
                    3 => 0.,
                    _ => f32::from_bits(FLOOR.to_bits() + i as u32 - 256),
                };
            }
            _ => {}
        }
    }
    (x, d)
}
fn trace<const T: u8>(set: usize) {
    let (x, d) = inputs(set);
    let (mut l, mut g, mut s) = ([0.; N], [0.; N], [0.; N]);
    for n in [1, 7, 16, 31, 64, 511, N] {
        let used = batch::<T>(&x[..n], &d[..n], &mut l[..n], &mut g[..n], &mut s[..n]);
        if T == PACKED && n == N {
            assert_eq!(used, 2 * N);
        }
        for i in 0..n {
            let (a, b) = if T == PACKED { single::<FAST>(x[i], d[i]) } else { single::<T>(x[i], d[i]) };
            assert_eq!((l[i].to_bits(), g[i].to_bits()), (a.to_bits(), b.to_bits()), "{set} {T} {n} {i}");
            if n == N && T != PACKED {
                println!("{set} {T} {i} {:08x} {:08x} {:08x} {:08x}", x[i].to_bits(), d[i].to_bits(), a.to_bits(), b.to_bits());
            }
        }
    }
}
struct Buffers {
    l: [f32; N],
    g: [f32; N],
    s: [f32; N],
}
fn timing<const T: u8>(n: usize, x: &[f32], d: &[f32], dst: &mut Buffers) -> f64 {
    let start = Instant::now();
    if n == 1 {
        for i in 0..65536 {
            bb(single::<T>(bb(x[i % N]), bb(d[i % N])));
        }
    } else {
        for i in 0..65536 / n {
            let a = i * n % N;
            bb(batch::<T>(bb(&x[a..a + n]), bb(&d[a..a + n]), bb(&mut dst.l[..n]), bb(&mut dst.g[..n]), bb(&mut dst.s[..n])));
            bb(&*dst);
        }
    }
    start.elapsed().as_secs_f64() * 1e9 / 65536.
}
pub fn run(arg: &str) {
    if arg == "pair-trace" {
        for set in 0..4 {
            trace::<FAST>(set);
            trace::<WIDE>(set);
            trace::<PORT>(set);
            trace::<PACKED>(set);
        }
    }
    if arg != "pair-cost" {
        return;
    }
    for set in 0..3 {
        let (x, d) = inputs(set);
        let mut out = Buffers { l: [0.; N], g: [0.; N], s: [0.; N] };
        for n in [1, 16, 64, 512] {
            let count = if n == 1 { 4 } else { 5 };
            let mut rows = [[0.; 11]; 5];
            for round in 0..13 {
                for i in 0..count {
                    let t = (i + round) % count;
                    let f = [timing::<FAST>, timing::<WIDE>, timing::<PORT>, timing::<STD>, timing::<PACKED>][t];
                    let elapsed = f(n, &x, &d, &mut out);
                    if round >= 2 {
                        rows[t][round - 2] = elapsed;
                    }
                }
            }
            for (t, mut row) in rows.into_iter().take(count).enumerate() {
                let m = med(&mut row);
                let mad = med(&mut row.map(|v| (v - m).abs()));
                println!("pair {set} {n} {t} {:.4} {m:.4} {mad:.4}", row[0]);
            }
        }
    }
}
