//! Selected binary32 witnesses beyond the half-maximum guarantee of ADR 0001.
//! This finite set does not imply a wider guaranteed domain.

use transit_audio_delay::History;

#[test]
fn finite_extremes_across_phase_exponents() {
    let mut storage = [0.; 2];
    let mut history = History::new(&mut storage).unwrap();
    let values = [f32::MAX, -f32::MAX, f32::MAX.next_down(), f32::MAX / 2., -0.];
    let fractions = [1, 2, 0x1f_ffff, 0x20_0000, 0x3f_ffff, 0x40_0000, 0x40_0001, 0x7f_fffe, 0x7f_ffff];
    for older in values {
        for newer in values {
            history.append(&[older, newer]);
            for exponent in 0..127 {
                for mantissa in fractions {
                    let phase = f32::from_bits((exponent << 23) | mantissa);
                    let result = history.read_linear(1, phase).unwrap();
                    assert!(result.is_finite(), "{older} {newer} {phase}");
                    let expected = (1. - phase) * newer + phase * older;
                    assert_eq!(result.to_bits(), expected.to_bits(), "{older} {newer} {phase}");
                }
            }
        }
    }
}

// Derive the words by symmetry and powers of two. Halving MAX drops
// its exponent by one without changing the significand. Halfway from
// zero to the least subnormal rounds to even zero, with the input sign.
#[test]
fn exact_dyadic_landmarks() {
    let mut storage = [0.; 2];
    let mut history = History::new(&mut storage).unwrap();
    let tiny = f32::from_bits(1);
    for (older, newer, phase, word) in [
        (-f32::MAX, f32::MAX, 0.5, 0_u32),
        (0., f32::MAX, 0.5, 0x7eff_ffff),
        (-f32::MAX, 0., 0.25, 0xfe7f_ffff),
        (tiny, 0., 0.5, 0),
        (-tiny, -0., 0.5, 0x8000_0000),
        (f32::from_bits(3), 0., 0.5, 2),
    ] {
        history.append(&[older, newer]);
        assert_eq!(history.read_linear(1, phase).unwrap().to_bits(), word, "{older} {newer} {phase}");
    }
}
