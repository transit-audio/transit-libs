#![deny(unsafe_code)]
mod follow;
mod kernel;
#[allow(unsafe_code)]
mod lanes;
mod pair;
mod reuse;
use kernel::*;
use std::{hint::black_box as bb, time::Instant};
const N: usize = 512;

fn canonical(x: f32) -> u32 {
    if x.is_nan() { 0x7fc00000 } else { x.to_bits() }
}
fn fixture<const K: u8>(i: usize) -> (f32, f32) {
    let mut state = (i as u32).wrapping_mul(0x9e3779b9).wrapping_add(0x1234567);
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state >> 8) as f32 / 16777216.
    };
    let a = random();
    let b = random();
    let x = match K {
        EXP => a * 28. - 14.,
        DB => a * 120. - 96.,
        PITCH => a * 192. - 96.,
        LOG => 0.001 + a * 20000.,
        _ => 0.0001 + 0.9999 * a,
    };
    (x, 4. * b)
}

fn edges<const K: u8>(i: usize) -> (f32, f32) {
    let (a, b) = fixture::<K>(i);
    let special = [
        -0.,
        0.,
        -1.,
        1.,
        2.,
        0.5,
        0.25,
        -2.,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
        f32::MIN_POSITIVE,
        f32::from_bits(1),
        -f32::from_bits(1),
        f32::MAX,
        f32::MIN,
        4.,
        -4.,
        1.5,
        3.,
    ];
    if i < 400 {
        return (special[i % 20], special[i / 20]);
    }
    if i < 4096 {
        return (a, b);
    }
    let x = match K {
        EXP => -126. + 253. * ((i * 7919 % 4096) as f32 / 4095.),
        DB => -720. + 1440. * ((i * 7919 % 4096) as f32 / 4095.),
        PITCH => -1440. + 2880. * ((i * 7919 % 4096) as f32 / 4095.),
        _ => {
            let e = if K == LOG { (i % 254) + 1 } else { (i % 60) + 97 };
            f32::from_bits(((e as u32) << 23) | ((i as u32).wrapping_mul(0x9e3779b9) & 0x7fffff))
        }
    };
    (x, 2. * b - 4.)
}

fn check<const K: u8, const T: u8>(print: bool) {
    for base in (0..8192).step_by(N) {
        let (xs, ys): (Vec<_>, Vec<_>) = (base..base + N).map(edges::<K>).unzip();
        for size in [1, 7, 16, 31, 64, 511, 512] {
            let mut dst = [123.; N + 2];
            assert!(block::<K, T>(&xs[..size], &ys[..size], &mut dst[1..=size]));
            assert_eq!((dst[0], dst[size + 1]), (123., 123.));
            if T == FAST {
                let mut v = [123.; N + 2];
                let done = lanes::dispatch::<K>(&xs[..size], &ys[..size], &mut v[1..=size]).unwrap();
                if size == N && base == N {
                    assert_eq!(done, N);
                }
                for j in 0..size + 2 {
                    assert_eq!(canonical(v[j]), canonical(dst[j]), "packed {K} {base} {size} {j}");
                }
            }
            for j in 0..size {
                let (x, y) = (xs[j], ys[j]);
                let z = canonical(scalar::<K, T>(x, y));
                assert_eq!(z, canonical(dst[1 + j]), "first mismatch {K} {T} {base} {j} {size}");
                if print && size == N {
                    println!("{K} {T} {} {:08x} {:08x} {z:08x}", base + j, x.to_bits(), y.to_bits());
                }
            }
        }
        let mut sentinel = [9.; 2];
        assert!(!block::<K, T>(&xs, &ys, &mut sentinel));
        assert_eq!(sentinel, [9.; 2]);
    }
}
#[inline(never)]
fn one<const K: u8, const T: u8>(x: f32, y: f32) -> f32 {
    scalar::<K, T>(x, y)
}
fn time<const K: u8, const T: u8>(width: usize, x: &[f32], y: &[f32], out: &mut [f32]) -> f64 {
    let start = Instant::now();
    if width == 1 && T != 4 {
        for i in 0..65536 {
            bb(one::<K, T>(bb(x[i % N]), bb(y[i % N])));
        }
    } else {
        for i in 0..65536 / width {
            let a = i * width % N;
            let r = a..a + width;
            if T == 4 {
                bb(lanes::dispatch::<K>(bb(&x[r.clone()]), bb(&y[r]), bb(&mut out[..width])).unwrap());
            } else {
                assert!(block::<K, T>(bb(&x[r.clone()]), bb(&y[r]), bb(&mut out[..width])));
            }
            bb(&*out);
        }
    }
    start.elapsed().as_secs_f64() * 1e9 / 65536.
}
fn med(a: &mut [f64]) -> f64 {
    a.sort_by(f64::total_cmp);
    a[a.len() / 2]
}
fn bench<const K: u8>() {
    let (x, y): (Vec<_>, Vec<_>) = (0..N).map(fixture::<K>).unzip();
    let mut output = [0.; N];
    for width in [1, 16, 64, 512] {
        let mut stats = [[0.; 11]; 5];
        for r in 0..13 {
            for i in 0..5 {
                let t = (i + r) % 5;
                let f = [time::<K, FAST>, time::<K, WIDE>, time::<K, PORT>, time::<K, STD>, time::<K, 4>][t];
                let ns = f(width, &x, &y, &mut output);
                if r >= 2 {
                    stats[t][r - 2] = ns;
                }
            }
        }
        for (t, mut v) in stats.into_iter().enumerate() {
            let m = med(&mut v);
            let d = med(&mut v.map(|a| (a - m).abs()));
            println!("cost {K} {width} {t} {:.4} {m:.4} {d:.4}", v[0]);
        }
    }
}
fn sweep<const T: u8>() {
    let mut count = 0;
    let mut worst = 0.;
    let mut prev = scalar::<LOG, T>(0.75, 0.);
    for i in 0.75f32.to_bits() + 1..=1.5f32.to_bits() {
        let v = scalar::<LOG, T>(f32::from_bits(i), 0.);
        if v < prev {
            count += 1;
        }
        worst = f32::max(worst, (v - prev).abs());
        prev = v;
    }
    println!("log mantissas {T} reversals={count} step={worst:e}");
}
fn seams<const K: u8, const T: u8>(div: f64) {
    let mut worst = 0f64;
    let mut back = 0;
    for j in -256..=256 {
        let x = if K == LOG { (1.5 * f64::from_bits(((j + 1023) as u64) << 52)) as f32 } else { (j as f64 * 0.5 / div) as f32 };
        if !admissible::<K>(&[x], &[]) {
            continue;
        }
        for (a, b) in [(x.next_down(), x), (x, x.next_up())] {
            let u = scalar::<K, T>(a, 0.) as f64;
            let v = scalar::<K, T>(b, 0.) as f64;
            if v < u {
                back += 1;
            }
            worst = worst.max(if K == LOG { (v - u).abs() } else { (v / u - 1.).abs() });
        }
    }
    println!("seams {K} {T} back={back} step={worst:e}");
}
fn main() {
    let arg = std::env::args().nth(1).unwrap();
    macro_rules! run_all{($($k:expr),*)=>{$(
 if arg=="trace"{check::<$k,FAST>(true);check::<$k,WIDE>(true);check::<$k,PORT>(true);}
 if arg=="bench"{bench::<$k>();}
 )*};}
    run_all!(EXP, LOG, DB, PITCH, POW, FIX, QUARTER, SQUARE, ROOT, THREE_HALVES, CUBE);
    reuse::run(&arg);
    pair::run(&arg);
    follow::run(&arg);
    if arg == "sweep" {
        sweep::<FAST>();
        sweep::<WIDE>();
        seams::<EXP, FAST>(1.);
        seams::<EXP, WIDE>(1.);
        seams::<DB, FAST>(core::f64::consts::LOG2_10 / 20.);
        seams::<DB, WIDE>(core::f64::consts::LOG2_10 / 20.);
        seams::<PITCH, FAST>(1. / 12.);
        seams::<PITCH, WIDE>(1. / 12.);
        seams::<LOG, FAST>(1.);
        seams::<LOG, WIDE>(1.);
    }
    if arg == "cpu" {
        #[cfg(target_arch = "x86_64")]
        println!("avx2={} fma={}", std::is_x86_feature_detected!("avx2"), std::is_x86_feature_detected!("fma"));
        #[cfg(target_arch = "aarch64")]
        println!("neon={}", std::arch::is_aarch64_feature_detected!("neon"));
    }
}
