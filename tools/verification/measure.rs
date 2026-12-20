//! Paired public API measurements. Inputs and state construction are outside the timer.
#![forbid(unsafe_code)]
use std::{hint::black_box as opaque, time::Instant};
use transit_audio_biquad::{Biquad, Coefficients};
use transit_audio_loudness::Integrated;

const LEN: usize = 131_072;

fn signal(i: usize) -> f32 {
    ((i * 73) % 257) as f32 / 128. - 1.
}

fn measure(name: &str, units: usize, mut run: impl FnMut(bool) -> f64) {
    let mut samples = [[0.; 9]; 2];
    for round in 0..10 {
        for mode in [round % 2, 1 - round % 2] {
            let elapsed = run(mode == 1);
            if round != 0 {
                samples[mode][round - 1] = elapsed * 1e9 / units as f64;
            }
        }
    }
    for (variant, mut values) in ["base", "new"].into_iter().zip(samples) {
        values.sort_by(f64::total_cmp);
        let median = values[4];
        let mut deviations = values.map(|x| (x - median).abs());
        deviations.sort_by(f64::total_cmp);
        println!("{name} {variant} {:.3} {median:.3} {:.3}", values[0], deviations[4]);
    }
}

fn biquad<const N: usize>(block: usize, kind: &str) {
    let mut h = 0x1234_5678u32;
    let input: [Vec<f32>; N] = std::array::from_fn(|lane| {
        (0..LEN)
            .map(|i| {
                h = h.wrapping_mul(1664525).wrapping_add(1013904223);
                match kind {
                    "silent" => 0.0,
                    "threshold" => (h as i32 as f32 / 2147483648.) * 6e-25,
                    _ => signal(i + 17 * lane),
                }
            })
            .collect()
    });
    let mut base = input.clone();
    let mut candidate = input.clone();
    let coeff = opaque(Coefficients::new([0.1, 0.2, 0.3], [-0.7, 0.12]).unwrap());
    let mut states = [[[0u32; 2]; N]; 2];
    measure(&format!("biquad/{kind}/{N}/{block}"), LEN * N, |new| {
        let mut filters = [coeff; N].map(Biquad::new);
        let data = if new { &mut candidate } else { &mut base };
        data.clone_from(&input);
        let t = Instant::now();
        for i in (0..LEN).step_by(block) {
            let mut planes = data.each_mut().map(|v| &mut v[i..i + block]);
            if new {
                assert!(Biquad::process_planar(&mut filters, opaque(&mut planes)));
            } else {
                for (f, plane) in filters.iter_mut().zip(opaque(planes)) {
                    f.process_block(plane);
                }
            }
        }
        let seconds = t.elapsed().as_secs_f64();
        states[new as usize] = filters.map(|f| f.state().map(f32::to_bits));
        opaque(data);
        seconds
    });
    assert_eq!(states[0], states[1]);
    for (lane, (a, b)) in base.iter().zip(&candidate).enumerate() {
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            assert_eq!(x.to_bits(), y.to_bits(), "lane={lane} frame={i}");
        }
    }
}

#[inline(never)]
fn current<const N: usize>(m: &mut Integrated<N>, data: &[[f32; N]]) {
    for frame in data {
        m.push(frame);
    }
}
#[inline(never)]
fn previous<const N: usize>(m: &mut prior::Integrated<N>, data: &[[f32; N]]) {
    for frame in data {
        m.push(frame);
    }
}
fn loudness<const N: usize>() {
    let data: Vec<[f32; N]> = (0..LEN).map(|i| std::array::from_fn(|j| signal(i + 17 * j))).collect();
    let mut a = prior::Integrated::new(48_000, [1.; N]).unwrap();
    let mut b = Integrated::new(48_000, [1.; N]).unwrap();
    measure(&format!("loudness/{N}"), LEN, |new| {
        let t = Instant::now();
        if new {
            current(&mut b, opaque(&data));
        } else {
            previous(&mut a, opaque(&data));
        }
        t.elapsed().as_secs_f64()
    });
    assert_eq!(a.gated_blocks(), b.gated_blocks());
    assert_eq!(a.integrated_lufs().map(f32::to_bits), b.integrated_lufs().map(f32::to_bits));
}
fn main() {
    for block in [32, 512] {
        for kind in ["active", "silent", "threshold"] {
            biquad::<4>(block, kind);
        }
        biquad::<2>(block, "active");
    }
    loudness::<1>();
    loudness::<2>();
    loudness::<4>();
    loudness::<6>();
    loudness::<8>();
}
