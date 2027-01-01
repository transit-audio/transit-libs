//! Development-only comparison. No public calibration selection.
#![forbid(unsafe_code)]
use std::{hint::black_box, time::Instant};
use transit_audio_pan::{Layout, Matrix, balance, constant_power};
use transit_math_portable::f64 as math;

type Pair = (f32, f32);
fn words((a, b): Pair) -> [u32; 2] {
    [a.to_bits(), b.to_bits()]
}

fn calibrated(p: f32, e: f64, center: u32) -> Pair {
    let m = p.abs();
    if p.is_nan() || m == 0.0 {
        let c = f32::from_bits(center);
        return (c, c);
    }
    let (near, far) = if m >= 1.0 {
        (1., 0.)
    } else {
        let x = (1.0 - f64::from(m)) * std::f64::consts::FRAC_PI_4;
        (math::pow(math::cos(x), e) as f32, math::pow(math::sin(x), e) as f32)
    };
    if p < 0.0 { (near, far) } else { (far, near) }
}

fn sweep(name: &str, law: fn(f32) -> Pair, linear: bool) -> u64 {
    let mut h = 0xcbf29ce484222325_u64;
    let mut last = law(0.);
    let mut minimum = 1.;
    for bits in 0..=1.0f32.to_bits() {
        let p = f32::from_bits(bits);
        let (far, near) = law(p);
        assert!(far <= last.0 && near >= last.1 && near <= 1.0, "{name} reversal at {bits:x}");
        assert_eq!(words(law(-p)), words((near, far)), "{name} mirror at {bits:x}");
        if p < 1.0 {
            assert!(far.is_normal());
            minimum = far;
        }
        if linear {
            assert_eq!(far.to_bits(), ((1. - f64::from(p)) as f32).to_bits());
        }
        last = (far, near);
        let pair = u64::from(far.to_bits()) | (u64::from(near.to_bits()) << 32);
        h = (h ^ pair).wrapping_mul(0x100000001b3);
    }
    assert_eq!(words(last), [0, 1f32.to_bits()]);
    println!("{name} count=1065353217 both-signs hash={h:016x} min={:08x}", minimum.to_bits());
    h
}

fn bench<T>(label: &str, mut op: impl FnMut(f32) -> T) {
    let mut ns = [0.; 11];
    for sample in &mut ns {
        let start = Instant::now();
        for i in 0..262_144 {
            let p = ((i * 173) % 4096) as f32 * (1. / 2048.) - 1.;
            black_box(op(black_box(p)));
        }
        *sample = start.elapsed().as_secs_f64() * 1e9 / 262_144.;
    }
    ns.sort_by(f64::total_cmp);
    let median = ns[5];
    let mut deviations = ns.map(|t| (t - median).abs());
    deviations.sort_by(f64::total_cmp);
    println!("pan ns/call {label} min={:.3} median={median:.3} MAD={:.3}", ns[0], deviations[5]);
}

fn main() {
    let mode = std::env::args().nth(1).unwrap();
    if mode == "sweep" || mode == "full" {
        assert_eq!(sweep("balance", balance, true), 0x70bda17cc88757df);
        assert_eq!(sweep("constant_power", constant_power, false), 0xb2c7da3c5d5adea8);
        if mode == "sweep" {
            return;
        }
    }
    references();
    bench("balance", balance);
    bench("constant_power", constant_power);
    for db in [0., 3., 4.5, 6.] {
        bench(&format!("gain-{db}"), |p| transit_audio_gain::pan_gains(p, black_box(-db)));
    }
    for (name, e, center) in CONFIG {
        bench(name, |p| calibrated(p, black_box(e), center));
    }
    let src = Layout::NineOneSix;
    bench("matrix", |_| Matrix::new(black_box(src), black_box(Layout::Stereo)).unwrap());
    let m = Matrix::new(src, Layout::Stereo).unwrap();

    let mut buffer = [[0.; 16]; 16];
    bench("copy", |_| black_box(&m).copy_to(black_box(&mut buffer)));
}

include!("references.rs");
