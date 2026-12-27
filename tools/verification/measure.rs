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
    let ratios = std::array::from_fn(|i| samples[1][i] / samples[0][i]);
    for (variant, mut values) in ["base", "new", "new/base"].into_iter().zip([samples[0], samples[1], ratios]) {
        values.sort_by(f64::total_cmp);
        let median = values[4];
        let mut deviations = values.map(|x| (x - median).abs());
        deviations.sort_by(f64::total_cmp);
        println!("{name} {variant} {:.3} {median:.3} {:.3}", values[0], deviations[4]);
    }
}

// Keep call boundaries alike for the scalar recurrence and block API.
#[inline(never)]
fn recurrence(filter: &mut Biquad, plane: &mut [f32]) {
    for sample in plane {
        *sample = filter.process_sample(*sample);
    }
}

fn biquad<const N: usize, const SCALAR: bool>(block: usize, kind: &str) {
    let mut h = 0x1234_5678u32;
    let input: [Vec<f32>; N] = std::array::from_fn(|lane| {
        (0..LEN)
            .map(|i| {
                h = h.wrapping_mul(1664525).wrapping_add(1013904223);
                match kind {
                    "silent" => 0.0,
                    "mid" if i % block == block / 2 => 1e-30,
                    "mid" => 0.0,
                    "late" => {
                        if (i + 1) % block == 0 {
                            1e-30
                        } else {
                            0.0
                        }
                    }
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
    let path = if SCALAR { "block-vs-samples" } else { "biquad" };
    measure(&format!("{path}/{kind}/{N}/{block}"), LEN * N, |new| {
        let mut filters = [coeff; N].map(Biquad::new);
        let data = if new { &mut candidate } else { &mut base };
        data.clone_from(&input);
        let t = Instant::now();
        for i in (0..LEN).step_by(block) {
            let mut planes = data.each_mut().map(|v| &mut v[i..i + block]);
            if SCALAR {
                for (f, plane) in filters.iter_mut().zip(opaque(planes)) {
                    if new {
                        f.process_block(plane);
                    } else {
                        recurrence(f, plane);
                    }
                }
            } else if new {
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
    for block in [LEN, 128, 512] {
        let mut a = prior::Integrated::new(48_000, [1.; N]).unwrap();
        let mut b = Integrated::new(48_000, [1.; N]).unwrap();
        // Start every timed pair with populated histograms.
        previous(&mut a, &data);
        current(&mut b, &data);
        let mut calls = 0;
        let mut readings = [vec![None; LEN / block], vec![None; LEN / block]];
        let label = if block == LEN { "push".to_owned() } else { format!("read-{block}") };
        measure(&format!("loudness/{N}/{label}"), LEN, |new| {
            let output = &mut readings[new as usize];
            let t = Instant::now();
            if new {
                if block == LEN {
                    current(&mut b, opaque(&data));
                } else {
                    for (frames, value) in opaque(&data).chunks_exact(block).zip(output) {
                        current(&mut b, frames);
                        *value = b.integrated_lufs().map(f32::to_bits);
                    }
                }
            } else if block == LEN {
                previous(&mut a, opaque(&data));
            } else {
                for (frames, value) in opaque(&data).chunks_exact(block).zip(output) {
                    previous(&mut a, frames);
                    *value = a.integrated_lufs().map(f32::to_bits);
                }
            }
            opaque(&readings[new as usize]);
            let seconds = t.elapsed().as_secs_f64();
            calls += 1;
            if calls % 2 == 0 {
                assert_eq!(a.gated_blocks(), b.gated_blocks());
                if block == LEN {
                    assert_eq!(a.integrated_lufs().map(f32::to_bits), b.integrated_lufs().map(f32::to_bits));
                }
                for (i, (x, y)) in readings[0].iter().zip(&readings[1]).enumerate() {
                    assert_eq!(x, y, "channels={N} block={block} read={i}");
                }
            }
            seconds
        });
    }
}
// Compare the same capacity, input and cache policy against the adoption pin.
fn padded<const N: usize>(active: usize) {
    let mut weights = [0.; N];
    weights[..active].fill(1.);
    let data: Vec<[f32; N]> = (0..LEN).map(|i| std::array::from_fn(|j| if j < active { signal(i + 17 * j) } else { 0. })).collect();
    let mut old = dense::Integrated::new(48_000, opaque(weights)).unwrap();
    let mut new = Integrated::new(48_000, opaque(weights)).unwrap();
    let mut reads = [vec![(0, None); LEN / 128], vec![(0, None); LEN / 128]];
    let mut calls = 0;
    let mut cache = [(0, None); 2];
    measure(&format!("cached/{N}/{active}"), LEN, |candidate| {
        let index = candidate as usize;
        let output = &mut reads[index];
        let cached = &mut cache[index];
        macro_rules! feed {
            ($meter:ident) => {{
                let meter = opaque(&mut $meter);
                for (block, reading) in opaque(&data).chunks_exact(128).zip(output) {
                    for frame in block {
                        meter.push(frame);
                    }
                    let count = meter.gated_blocks();
                    if cached.0 != count {
                        *cached = (count, meter.integrated_lufs().map(f32::to_bits));
                    }
                    *reading = *cached;
                }
            }};
        }
        let start = Instant::now();
        if candidate {
            feed!(new)
        } else {
            feed!(old)
        }
        opaque(&reads[index]);
        let elapsed = start.elapsed().as_secs_f64();
        calls += 1;
        if calls % 2 == 0 {
            for (i, (a, b)) in reads[0].iter().zip(&reads[1]).enumerate() {
                assert_eq!(a, b, "capacity={N} active={active} read={i}");
            }
        }
        elapsed
    });
}

// One extra word makes the stride odd in units of eight bytes on the
// measured layouts. Verify coverage instead of assuming a Rust field order.
#[repr(C)]
struct Slot<T> {
    state: T,
    pad: u64,
}

fn placements<T>(mut make: impl FnMut() -> T) -> Vec<Slot<T>> {
    (0..512).map(|_| Slot { state: make(), pad: 0 }).collect()
}

fn ordered<T>(slots: &mut [Slot<T>]) -> Vec<(usize, &mut T)> {
    let mut states: Vec<_> = slots.iter_mut().map(|s| (std::ptr::from_ref(&s.state).addr() % 4096, &mut s.state)).collect();
    states.sort_unstable_by_key(|pair| pair.0);
    for (i, (offset, _)) in states.iter().enumerate() {
        assert_eq!(*offset, i * 8, "layout cannot cover every eight-byte offset");
    }
    states
}

fn placement_sweep() {
    let data: Vec<[f32; 6]> = (0..LEN).map(|i| std::array::from_fn(|j| signal(i + 17 * j))).collect();
    let mut base = placements(|| prior::Integrated::new(48_000, [1.; 6]).unwrap());
    let mut candidate = placements(|| Integrated::new(48_000, [1.; 6]).unwrap());
    for ((offset, a), (_, b)) in ordered(&mut base).into_iter().zip(ordered(&mut candidate)) {
        measure(&format!("placement/6/{offset}"), LEN, |new| {
            let t = Instant::now();
            if new {
                current(b, opaque(&data));
            } else {
                previous(a, opaque(&data));
            }
            t.elapsed().as_secs_f64()
        });
        assert_eq!(a.gated_blocks(), b.gated_blocks(), "offset={offset}");
        assert_eq!(a.integrated_lufs().map(f32::to_bits), b.integrated_lufs().map(f32::to_bits), "offset={offset}");
    }
}

fn sinc_setup() {
    use transit_audio_resample::{SincTable, TABLE_LEN};

    let mut storage = [([0.0; TABLE_LEN], [0.0; TABLE_LEN]); 2];
    measure("sinc/setup", 5, |new| {
        let (values, deltas) = &mut storage[usize::from(new)];
        let start = Instant::now();
        if new {
            for _ in 0..5 {
                opaque(SincTable::prepare(opaque(values), opaque(deltas)));
            }
        } else {
            for _ in 0..5 {
                opaque(original_table::SincTable::prepare(opaque(values), opaque(deltas)));
            }
        }
        start.elapsed().as_secs_f64()
    });
    for i in 0..TABLE_LEN {
        assert_eq!(storage[0].0[i].to_bits(), storage[1].0[i].to_bits(), "value {i}");
        assert_eq!(storage[0].1[i].to_bits(), storage[1].1[i].to_bits(), "delta {i}");
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--placement") {
        return placement_sweep();
    }
    sinc_setup();
    for block in [32, 512] {
        for kind in ["active", "silent", "threshold"] {
            biquad::<4, false>(block, kind);
        }
        biquad::<2, false>(block, "active");
        for kind in ["active", "silent", "mid", "late"] {
            biquad::<1, true>(block, kind);
            biquad::<2, true>(block, kind);
        }
    }
    loudness::<1>();
    loudness::<2>();
    loudness::<4>();
    loudness::<6>();
    loudness::<8>();
    padded::<1>(1);
    padded::<2>(2);
    padded::<6>(6);
    for active in [0, 1, 2, 6, 8, 16] {
        padded::<16>(active);
    }
}
