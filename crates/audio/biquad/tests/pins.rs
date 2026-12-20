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
