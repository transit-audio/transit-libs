//! Existing portable gain specializations on every binary32 input in [-80,0].
use transit_math_portable::{f32 as p, f64 as q};

fn main() {
    let mut worst = [0f64; 3];
    let mut words = [0u32; 3];
    let mut prev = [0f32; 3];
    let mut backwards = [0u64; 3];
    let mut differ = [0u64; 3];
    for bits in (0..=80f32.to_bits()).rev() {
        let x = -f32::from_bits(bits);
        let values = [
            p::exp2(x * (core::f32::consts::LOG2_10 / 20.)),
            q::exp2(x as f64 * (core::f64::consts::LOG2_10 / 20.)) as f32,
            p::exp2(x * core::f32::consts::LOG2_10 / 20.),
        ];
        for (k, y) in values.into_iter().enumerate() {
            let delta = (20. * f64::from(y).log10() - f64::from(x)).abs();
            if delta > worst[k] {
                worst[k] = delta;
                words[k] = x.to_bits();
            }
            backwards[k] += u64::from(y < prev[k]);
            differ[k] += u64::from(y != values[1]);
            prev[k] = y;
        }
    }
    for k in 0..3 {
        println!("{} {:.10e} {:08x} {} {}", [0, 1, 7][k], worst[k], words[k], backwards[k], differ[k]);
    }
}
