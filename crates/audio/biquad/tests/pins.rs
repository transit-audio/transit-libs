//! Independent consumer fixtures from ADR 0001.
use transit_audio_biquad::{Biquad, Coefficients};

fn section([a, b, c, d, e]: [f32; 5]) -> Option<Coefficients> {
    Coefficients::new([a, b, c], [d, e])
}
fn memories(filter: &Biquad) -> [u32; 2] {
    filter.state().map(f32::to_bits)
}

#[test]
fn validate_each_term_without_stability_policy() {
    for index in 0..5 {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut terms = [0.0; 5];
            terms[index] = bad;
            assert!(section(terms).is_none());
        }
    }
    assert!(section([f32::MAX, f32::MIN, -0.0, f32::MIN, f32::MAX]).is_some());
}

#[test]
fn impulse_and_mixed_tail() {
    let c = section([0.71, -0.31, 0.19, -0.47, 0.23]).unwrap();
    let mut single = Biquad::new(c);
    assert_eq!(memories(&single), [0; 2]);
    // Regenerate in Python by round-tripping each literal and each
    // arithmetic operation of ADR 0001 through struct.pack/unpack('f').
    // Each row is output, delayed first term, delayed second term.
    let rows = [
        [0x3f35c28f, 0x3cc22680, 0x3cdab9f8],
        [0x3cc22680, 0x3d1afd12, 0xbbb29e4d],
        [0x3d1afd12, 0x3c4a11be, 0xbc0e96e8],
        [0xbf206d39, 0xbcc68b34, 0xbcdc1780],
        [0x3d813745, 0xbd10c370, 0x3c112307],
        [0xbd10c370, 0xbbfe096e, 0x3c052eaf],
    ];
    let input = [1.0, 0.0, 0.0, -0.9, 0.123, 0.0];
    for (x, [y, p, q]) in input.into_iter().zip(rows) {
        assert_eq!(single.process_sample(x).to_bits(), y);
        assert_eq!(memories(&single), [p, q]);
    }
    for split in 0..=input.len() {
        let mut block = Biquad::new(c);
        let mut data = input;
        block.process_block(&mut data[..split]);
        let before = memories(&block);
        block.process_block(&mut []);
        assert_eq!(memories(&block), before);
        block.process_block(&mut data[split..]);
        assert_eq!(data.map(f32::to_bits), rows.map(|row| row[0]));
        assert_eq!(memories(&block), memories(&single));
    }
}

#[test]
fn swapping_keeps_delays_and_reset_keeps_coefficients() {
    let mut f = Biquad::new(section([1., 2., 3., 0., 0.]).unwrap());
    f.process_sample(1.);
    f.set_coefficients(section([-2., 0., 0., 0., 0.]).unwrap());
    assert_eq!(memories(&f), [2f32.to_bits(), 3f32.to_bits()]);
    assert_eq!(f.process_sample(1.).to_bits(), 0);
    assert_eq!(memories(&f), [3f32.to_bits(), 0]);
    f.reset();
    assert_eq!(memories(&f), [0; 2]);
    assert_eq!(f.process_sample(1.).to_bits(), (-2f32).to_bits());
}

#[test]
fn flush_only_affected_delays() {
    let tiny = 1e-25f32;
    let over = tiny.next_up();
    for sign in [1., -1.] {
        for (a, b, p, q) in [(tiny, over, 0, (sign * over).to_bits()), (over, tiny, (sign * over).to_bits(), 0)] {
            let mut f = Biquad::new(section([tiny, a, b, 0., 0.]).unwrap());
            assert_eq!(f.process_sample(sign).to_bits(), (sign * tiny).to_bits());
            assert_eq!(memories(&f), [p, q]);
        }
    }
    for (a, b, p, q) in [(f32::MAX, 1., 0, 2f32.to_bits()), (1., f32::MIN, 2f32.to_bits(), 0)] {
        let mut f = Biquad::new(section([1., a, b, 0., 0.]).unwrap());
        assert_eq!(f.process_sample(2.).to_bits(), 2f32.to_bits());
        assert_eq!(memories(&f), [p, q]);
    }
    let mut identity = Biquad::new(section([1., 0., 0., 0., 0.]).unwrap());
    for x in [f32::MAX, f32::MIN, f32::from_bits(1), -f32::from_bits(1)] {
        assert_eq!(identity.process_sample(x).to_bits(), x.to_bits());
    }
    assert_eq!(identity.process_sample(-0.0).to_bits(), 0);
}

#[test]
fn cancellation_visits_all_four_memory_pairs() {
    // Two unit delays. Opposite impulses cancel at their overlap.
    let c = section([0., 1., 1., 0., 0.]).unwrap();
    let mut f = Biquad::new(c);
    let mut samples = [1., -1., 0., 0.];
    let expected = [0f32, 1., 0., -1.].map(f32::to_bits);
    let states = [[1f32, 1.], [0., -1.], [-1., 0.], [0., 0.]];
    for ((x, y), state) in samples.into_iter().zip(expected).zip(states) {
        assert_eq!(f.process_sample(x).to_bits(), y);
        assert_eq!(memories(&f), state.map(f32::to_bits));
    }
    f.process_block(&mut samples);
    assert_eq!(samples.map(f32::to_bits), expected);
    assert_eq!(memories(&f), [0; 2]);
}

#[test]
fn bad_output_clears_both_and_recovers_inside_block() {
    for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX] {
        let c = section([2., 3., 4., 0., 0.]).unwrap();
        let mut f = Biquad::new(c);
        f.process_sample(1.);
        assert_eq!(f.process_sample(x).to_bits(), 0);
        assert_eq!(memories(&f), [0; 2]);
        let mut data = [1., x, 1., 0., 0.];
        f.process_block(&mut data);
        assert_eq!(data.map(f32::to_bits), [2f32, 0., 2., 3., 4.].map(f32::to_bits));
    }
}

#[test]
fn planar_rejects_the_whole_block_before_processing() {
    let c = section([1., 1., 1., 0., 0.]).unwrap();
    let mut filters = [c; 5].map(Biquad::new);
    for f in &mut filters {
        f.process_sample(2.);
    }
    let before = filters.each_ref().map(memories);
    let mut audio = [[1., 2.]; 5];
    let mut channels = audio.each_mut().map(|x| x.as_mut_slice());
    assert!(!Biquad::process_planar(&mut filters, &mut channels[..4]));
    assert!(!Biquad::process_planar(&mut filters[..4], &mut channels));
    channels[4] = &mut [];
    assert!(!Biquad::process_planar(&mut filters, &mut channels));
    assert_eq!(filters.each_ref().map(memories), before);
    assert_eq!(audio, [[1., 2.]; 5]);
    assert!(Biquad::process_planar(&mut [], &mut []));
}

#[test]
fn planar_silence_preserves_tails_and_normalizes_negative_zero() {
    let mut filters = [section([1., 1., 1., 0., 0.]).unwrap(); 4].map(Biquad::new);
    let mut audio = [[0.; 32]; 4];
    let run = |f: &mut [Biquad], data: &mut [[f32; 32]; 4]| {
        assert!(Biquad::process_planar(f, &mut data.each_mut().map(|p| p.as_mut_slice())));
    };
    run(&mut filters, &mut audio);
    assert_eq!(filters.each_ref().map(memories), [[0; 2]; 4]);
    audio[3][31] = -0.;
    run(&mut filters, &mut audio);
    assert_eq!(audio[3][31].to_bits(), 0);
    audio[3][31] = 1.;
    run(&mut filters, &mut audio);
    assert_eq!(audio[3][31], 1.);
    audio[3][31] = 0.;
    run(&mut filters, &mut audio);
    assert_eq!(&audio[3][..3], &[1., 1., 0.]);
    assert_eq!(filters.each_ref().map(memories), [[0; 2]; 4]);
}

#[test]
fn planar_matches_independent_channels_across_partitions() {
    for count in 1..=13 {
        let c = section([1., 1., 0., 0., 0.]).unwrap();
        let make = || (0..count).map(|_| Biquad::new(c)).collect::<Vec<_>>();
        let (mut scalar, mut planar) = (make(), make());
        let mut seed = 0x17ae_1234u32;
        for (block, n) in [1, 0, 31, 32, 257, 512, 3, 1].into_iter().enumerate() {
            let mut input = vec![vec![0.; n + 2]; count];
            for (lane, samples) in input.iter_mut().enumerate() {
                if block == 5 {
                    scalar[lane].reset();
                    planar[lane].reset();
                }
                let coeff = section([0.125 * (lane + 1) as f32, -0.5, 0.25, if block % 2 == 0 { -0.7 } else { 0.375 }, 0.12]).unwrap();
                for f in [&mut scalar[lane], &mut planar[lane]] {
                    f.set_coefficients(coeff);
                }
                for (i, x) in samples[1..=n].iter_mut().enumerate() {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    *x = match (i + lane) % 37 {
                        0 => f32::NAN,
                        1 => f32::INFINITY,
                        2 => f32::NEG_INFINITY,
                        3 => -0.,
                        4 => f32::from_bits(1),
                        5 => 1e-25,
                        6 => f32::MAX,
                        7 => -1e-25_f32.next_up(),
                        _ => f32::from_bits(seed),
                    };
                }
            }
            let mut expected = input.clone();
            for (f, data) in scalar.iter_mut().zip(&mut expected) {
                f.process_block(&mut data[1..=n]);
            }
            let mut channels: Vec<_> = input.iter_mut().map(|v| &mut v[1..=n]).collect();
            assert!(Biquad::process_planar(&mut planar, &mut channels));
            for lane in 0..count {
                for (i, (a, b)) in input[lane].iter().zip(&expected[lane]).enumerate() {
                    assert_eq!(a.to_bits(), b.to_bits(), "width={count} block={block} lane={lane} index={i}");
                }
                assert_eq!(memories(&planar[lane]), memories(&scalar[lane]), "block={block} lane={lane}");
            }
        }
    }
}

#[test]
fn clear_blocks_preserve_sample_signs_and_delayed_output() {
    for gain in [-f32::MAX, -1.0, -0.0, 0.0, f32::from_bits(1), f32::MAX] {
        let c = section([gain, 0.0, 1.0, 0.0, 0.0]).unwrap();
        let mut scalar = Biquad::new(c);
        let mut block = Biquad::new(c);
        for last in [0.0, -0.0, 1.0, 0.0, f32::INFINITY, 0.0] {
            let mut data = [0.0; 33];
            data[32] = last;
            let expected = data.map(|x| scalar.process_sample(x).to_bits());
            block.process_block(&mut data);
            assert_eq!(data.map(f32::to_bits), expected);
            assert_eq!(memories(&block), memories(&scalar));
        }
    }
}

#[test]
fn every_prefix_length_matches_scalar_in_planar_remainders() {
    let c = section([-1.0, 0.25, -0.5, 0.125, 0.0]).unwrap();
    for first in 0..=33 {
        for input in [-0.0, f32::from_bits(1), 1e-30, 1.0, f32::INFINITY, f32::NAN] {
            let mut filters = [c; 6].map(Biquad::new);
            let mut scalar = Biquad::new(c);
            let mut data = [[0.0; 33]; 6];
            if first < 33 {
                data[4][first] = input;
                data[5][first] = 1.0;
            }
            let expected = data[4].map(|x| scalar.process_sample(x).to_bits());
            let mut other = Biquad::new(c);
            let delayed = data[5].map(|x| other.process_sample(x).to_bits());
            assert!(Biquad::process_planar(&mut filters, &mut data.each_mut().map(|x| x.as_mut_slice())));
            assert_eq!(data[4].map(f32::to_bits), expected);
            assert_eq!(data[5].map(f32::to_bits), delayed);
            assert_eq!(memories(&filters[4]), memories(&scalar));
            assert_eq!(memories(&filters[5]), memories(&other));
        }
    }
}
