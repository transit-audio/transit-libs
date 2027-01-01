//! Isolated scalar comparisons, fallback paths, and a wider ratio.
use super::*;
use transit_math_portable::{f32 as p, f64 as q};

#[inline(never)]
fn single<const K: u8>(x: f32) -> f32 {
    match K {
        0 => p::exp2(x * (core::f32::consts::LOG2_10 / 20.)),
        1 => q::exp2(x as f64 * (core::f64::consts::LOG2_10 / 20.)) as f32,
        2 => 10f32.powf(x / 20.),
        3 => fast_exp(x * (core::f32::consts::LOG2_10 / 20.)),
        4 => 20. * x.log10(),
        5 => 20. * p::log10(x),
        6 => fast_log(x) * (20. * core::f32::consts::LOG10_2),
        7 => p::exp2(x * core::f32::consts::LOG2_10 / 20.),
        _ => p::powf(10., x / 20.),
    }
}
#[inline(never)]
fn full_ratio(a: f32, b: f32, out: &mut [f32]) {
    let n = out.len() - 1;
    let r = q::exp2((b as f64 - a as f64) / n as f64);
    let mut v = q::exp2(a as f64);
    for x in &mut out[..n] {
        *x = v as f32;
        v *= r;
    }
    out[n] = q::exp2(b as f64) as f32;
}
fn stats(tag: &str, k: u8, n: usize, mut a: [f64; 11]) {
    let m = med(&mut a);
    let d = med(&mut a.map(|x| (x - m).abs()));
    println!("follow {tag} {k} {n} {:.4} {m:.4} {d:.4}", a[0]);
}
fn fallback<const K: u8>(x: &[f32], y: &[f32], out: &mut [f32], packed: bool) {
    let mut rows = [[0.; 11]; 2];
    let n = out.len();
    let mut bad = x.to_vec();
    bad[n / 2] = match K {
        EXP => 128.,
        DB => -721.,
        PITCH => 1441.,
        _ => 0.,
    };
    for (j, input) in [x, &bad].iter().enumerate() {
        let used = lanes::dispatch::<K>(input, y, out).unwrap();
        assert_eq!(used, if j == 0 { n } else { 0 });
        for i in 0..n {
            assert_eq!(canonical(out[i]), canonical(scalar::<K, FAST>(input[i], y[i])));
        }
    }
    if !packed {
        return;
    }
    for r in 0..13 {
        for t in 0..2 {
            let slot = (r + t) % 2;
            let data = if slot == 0 { x } else { &bad };
            let start = Instant::now();
            for _ in 0..65536 / n {
                bb(lanes::dispatch::<K>(bb(data), bb(y), bb(out)).unwrap());
                bb(&*out);
            }
            if r >= 2 {
                rows[slot][r - 2] = start.elapsed().as_secs_f64() * 1e9 / 65536.;
            }
        }
    }
    stats("admit", K, n, rows[0]);
    stats("reject", K, n, rows[1]);
}
pub fn run(arg: &str) {
    let trace = arg == "follow-trace";
    if !trace && arg != "follow-cost" {
        return;
    }
    let x: [f32; N] = std::array::from_fn(|i| fixture::<POW>(i).0);
    let db = x.map(|v| -80. * v);
    let funcs = [single::<0>, single::<1>, single::<2>, single::<3>, single::<4>, single::<5>, single::<6>, single::<7>, single::<8>];
    if trace {
        let join = |a, b| scalar::<POW, FAST>(f32::from_bits(a), f32::from_bits(b)).to_bits();
        assert_eq!((join(0x4e800000, 0x404fc3e4), join(0x4e800001, 0x404fc3e4)), (0x7027b923, 0x7027b918));
        assert_eq!((join(0x3fcf321e, 0x40800000), join(0x3fcf321e, 0x40800001)), (0x40dbb3b2, 0x40dbb3ad));
        for (k, f) in funcs.into_iter().enumerate() {
            if k == 2 || k == 4 {
                continue;
            }
            for i in 0..N {
                println!("scalar {k} {i} {:08x}", f(if (4..=6).contains(&k) { x[i] } else { db[i] }).to_bits());
            }
        }
    } else {
        let mut rows = [[0.; 11]; 9];
        for r in 0..13 {
            for j in 0..9 {
                let k = (r + j) % 9;
                let input = if (4..=6).contains(&k) { &x } else { &db };
                let f = bb(funcs[k]);
                let start = Instant::now();
                for i in 0..65536 {
                    bb(f(bb(input[i % N])));
                }
                if r >= 2 {
                    rows[k][r - 2] = start.elapsed().as_secs_f64() * 1e9 / 65536.;
                }
            }
        }
        for (i, row) in rows.into_iter().enumerate() {
            stats("scalar", i as u8, 1, row);
        }
    }
    for n in [16, 64, 512] {
        let out = &mut [0.; N][..n];
        for (a, b) in [(-12., 12.), (12., -12.), (-1., -0.99999), (0., 0.), (-60., 60.), (60., -60.)] {
            if trace {
                full_ratio(a, b, out);
                for (i, v) in out.iter().enumerate() {
                    println!("ratio {n} {a} {b} {i} {:08x}", v.to_bits());
                }
            }
        }
        if !trace {
            let mut row = [0.; 11];
            for r in 0..13 {
                let start = Instant::now();
                for _ in 0..65536 / n {
                    full_ratio(bb(1.75), bb(3.75), bb(out));
                    bb(&*out);
                }
                if r >= 2 {
                    row[r - 2] = start.elapsed().as_secs_f64() * 1e9 / 65536.;
                }
            }
            stats("ratio", 0, n, row);
        }
        macro_rules! all{($($k:expr),*)=>{$(fallback::<$k>(&x[..n],&x[..n],out,!trace);)*};}
        all!(EXP, LOG, DB, PITCH, POW, FIX, QUARTER, SQUARE, ROOT, THREE_HALVES, CUBE);
    }
}
