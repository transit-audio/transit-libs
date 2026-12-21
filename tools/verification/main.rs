#![deny(unsafe_code)]
#[cfg(packed)]
#[allow(unsafe_code)]
mod packed;

use transit_audio_biquad::{Biquad, Coefficients};
use transit_audio_loudness::Integrated;
use transit_audio_resample::{Interleaved, SincTable, TABLE_LEN, read_frame};
use transit_audio_smoothing::Smoother;

fn clock() {
    use transit_time_device_clock::{Direction, Estimator, Key, Observation, Quality};
    let key = Key { domain: 9, generation: 1, direction: Direction::Output };
    let mut fit = Estimator::new(key);
    // The timing errors have zero sum and zero first moment. The fitted
    // line has exactly the same slope and intercept as the ideal clock.
    for (i, jitter) in [0, 300, -600, 300, 0].into_iter().enumerate() {
        let ns = i as i64 * 25_000_000;
        fit.update(Observation {
            key,
            first_frame: i as u64 * 1_200,
            frames: 1_200,
            nominal_hz: 48_000,
            host_ns: (ns + jitter) as u64,
            backend_callback_ns: ns,
            backend_frame_ns: ns + 2_000_000,
            quality: Quality::BackendEstimate,
            source_uncertainty_ns: None,
            discontinuity: false,
        });
    }
    let map = fit.snapshot().unwrap();
    let info = map.info();
    println!(
        "clock/fit period={:016x} offset={:016x} residual={:016x} last={}",
        info.period_ns.to_bits(),
        info.offset_ns.to_bits(),
        info.residual_ns.to_bits(),
        info.last_frame
    );
    for f in [0, 1, 2, 4_800, 10_800] {
        let host = map.frame_to_host(key, f, 100_000_000).unwrap();
        let back = map.host_to_frame(key, host.value, 100_000_000).unwrap();
        println!("clock/frame={f} host={} inverse={}", host.value, back.value);
    }
}

fn bits(x: f32) -> String {
    if x.is_nan() { "nan".into() } else { format!("{:08x}", x.to_bits()) }
}

fn observation(key: &str, values: &[(&str, f32)]) {
    print!("{key}");
    for (name, value) in values {
        print!(" {name}={}", bits(*value));
    }
    println!();
}

fn signal(i: usize) -> f32 {
    let h = (i as u32).wrapping_mul(0x9e37_79b9);
    let h = (h ^ (h >> 16)).wrapping_mul(0x85eb_ca6b);
    (h as i32 as f32) / 2_147_483_648.0
}

fn biquad() {
    let mut filters: [Biquad; 8] = std::array::from_fn(|_| Biquad::new(Coefficients::new([1., 0., 0.], [0.; 2]).unwrap()));
    let mut planar = [Coefficients::new([1., 0., 0.], [0.; 2]).unwrap(); 8].map(Biquad::new);
    #[cfg(packed)]
    let mut delay = [[0.; 8]; 2];
    #[cfg(packed)]
    let mut calls = 0;
    for frame in 0..16 {
        let [b0, b1, b2, a1, a2] = match frame {
            0..=2 => [1., 1., 0., 0., 0.],
            3..=9 => [0.1, 0.2, 0.3, -0.7, 0.12],
            _ => [2., -0.6, 0.25, 0.375, -0.25],
        };
        let c = Coefficients::new([b0, b1, b2], [a1, a2]).unwrap();
        if frame == 12 {
            for filter in filters.iter_mut().chain(&mut planar) {
                filter.reset();
            }
            #[cfg(packed)]
            {
                delay = [[0.; 8]; 2];
            }
        }
        let x = match frame {
            0 => [0., -0., f32::from_bits(1), -f32::from_bits(1), 1e-25, 1e-25_f32.next_up(), -1e-25_f32.next_up(), 1.],
            6 | 11 => [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, -f32::MAX, 0., 0.5, -0.5],
            12 => [1e-25, -1e-25, 0., -0., 1., -1., f32::MIN_POSITIVE, -f32::MIN_POSITIVE],
            _ => std::array::from_fn(|lane| signal(8 * frame + lane)),
        };
        for filter in &mut planar {
            filter.set_coefficients(c);
        }
        let mut planes = x.map(|sample| [sample]);
        assert!(Biquad::process_planar(&mut planar, &mut planes.each_mut().map(|p| p.as_mut_slice())));
        #[cfg(packed)]
        let raw = {
            let values = packed::compute(&[x, delay[0], delay[1], [b0; 8], [b1; 8], [b2; 8], [a1; 8], [a2; 8]]);
            calls += 1;
            values
        };
        for (lane, filter) in filters.iter_mut().enumerate() {
            filter.set_coefficients(c);
            let y = filter.process_sample(x[lane]);
            let [first, second] = filter.state();
            let key = format!("biquad/frame={frame}/lane={lane}");
            let [p, q] = planar[lane].state();
            for (field, expected, actual) in [("output", y, planes[lane][0]), ("first", first, p), ("second", second, q)] {
                assert_eq!(bits(expected), bits(actual), "{key} input={} {field} scalar vs planar", bits(x[lane]));
            }
            #[cfg(packed)]
            {
                let witness = raw[3][lane];
                assert_eq!(witness, raw[0][lane] << 1, "{key} packed magnitude");
                let finite = witness < (f32::INFINITY.to_bits() << 1);
                let output = if finite { f32::from_bits(raw[0][lane]) } else { 0. };
                for (index, word) in delay.iter_mut().enumerate() {
                    let z = f32::from_bits(raw[index + 1][lane]);
                    word[lane] = if finite && z.is_finite() && z.abs() > 1e-25 { z } else { 0. };
                }
                for (field, expected, actual) in [("output", y, output), ("first", first, delay[0][lane]), ("second", second, delay[1][lane])] {
                    assert_eq!(bits(expected), bits(actual), "{key} input={} {field} scalar vs packed", bits(x[lane]));
                }
            }
            observation(&key, &[("input", x[lane]), ("output", y), ("first", first), ("second", second)]);
        }
    }
    #[cfg(packed)]
    eprintln!("packed frames={calls} lanes={} tails={}", calls * 8, packed::check_tails());
}

fn loudness<const N: usize>() {
    let mut m = Integrated::<N>::new(1005, std::array::from_fn(|i| [1., 1., 1., 0., 1.41, 1.41][i % 6])).unwrap();
    for frame in 0..1213 {
        if frame == 707 {
            m.reset();
        }
        let mut x = std::array::from_fn(|lane| signal(frame + 17 * lane) * [0.5, 0., 0.0002, 0.25, 0.0001, 1.][frame / 101 % 6]);
        if frame % 53 == 0 {
            x[frame % N] = [f32::NAN, f32::INFINITY, -0., f32::from_bits(1)][frame % 4];
        }
        m.push(&x);
        if frame % 101 == 100 || matches!(frame, 402 | 404 | 707 | 1109 | 1111) {
            let level = m.integrated_lufs().map(bits).unwrap_or_else(|| "none".into());
            println!("loudness/channels={N}/frame={frame} count={} lufs={level}", m.gated_blocks());
        }
    }
}

fn reader() {
    let mut values = [0.; TABLE_LEN];
    let mut deltas = [0.; TABLE_LEN];
    let table = SincTable::prepare(&mut values, &mut deltas);
    let samples: Vec<_> = (0..2048).map(signal).collect();
    let src = Interleaved::new(&samples, 2);
    for (index, q) in [0.91875, 1., 48000. / 44100., 2., 3.7, 8., 32.].into_iter().enumerate() {
        for (frame, x) in [-0.25, 0., 15.875, 512., 512.375, 1023.75, 1024.].into_iter().enumerate() {
            let mut pair = [0.; 2];
            read_frame(&table, &src, x, q, &mut pair);
            observation(&format!("reader/rate={index}/frame={frame}"), &[("left", pair[0]), ("right", pair[1])]);
        }
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--probe") {
        #[cfg(target_arch = "x86_64")]
        assert!(is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma"));
        #[cfg(target_arch = "aarch64")]
        assert!(std::arch::is_aarch64_feature_detected!("neon"));
        println!("{}", std::env::consts::ARCH);
        return;
    }
    biquad();
    let mut s = Smoother::new(-0., 0.75).unwrap();
    for (frame, target) in [-0., 1., 1., -0.25, f32::NAN, 2., 0., -0.].into_iter().enumerate() {
        let accepted = s.set_target(target);
        observation(&format!("smoothing/frame={frame}/accepted={accepted}"), &[("target", s.target()), ("value", s.step())]);
    }
    loudness::<1>();
    loudness::<2>();
    loudness::<4>();
    loudness::<6>();
    loudness::<8>();
    loudness::<64>();
    reader();
    let samples = [f32::NAN, -0.0, f32::NEG_INFINITY, f32::from_bits(0x8000_0001), -1.5, 0.25, f32::INFINITY, f32::MAX];
    for end in [0, 3, 4, 7, 8] {
        observation(&format!("peak/length={end}"), &[("peak", transit_audio_peak::sample_peak(&samples[..end]))]);
    }
    use transit_audio_pcm::*;
    for (index, x) in [-1.0, -0.5, -0.0, 1.0, f32::NAN, f32::from_bits(0x3f7f_ffff)].into_iter().enumerate() {
        let a = encode_i16_le(x);
        let b = encode_i24_le(x);
        let c = encode_i32_le(x);
        println!("pcm/frame={index} i16={a:02x?} i24={b:02x?} i32={c:02x?}");
        observation(&format!("pcm/read={index}"), &[("i16", decode_i16_le(a)), ("i24", decode_i24_le(b)), ("i32", decode_i32_le(c))]);
    }
    clock();
}
