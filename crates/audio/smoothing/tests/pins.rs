//! Independent consumer fixtures from ADR 0001.
use transit_audio_smoothing::Smoother;

fn state(s: &Smoother) -> [u32; 3] {
    [s.value(), s.target(), s.coefficient()].map(f32::to_bits)
}

#[test]
fn invalid_updates_are_atomic() {
    let mut s = Smoother::new(f32::MAX, 0.25).unwrap();
    assert!(s.set_target(1.0));
    let before = state(&s);
    for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(Smoother::new(v, 0.5).is_none());
        assert!(!s.set_target(v));
        assert_eq!(state(&s), before);
    }
    assert!(!s.set_target(f32::MIN));
    assert_eq!(state(&s), before);
    for c in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -f32::from_bits(1), 1.0, 1.0_f32.next_up()] {
        assert!(Smoother::new(0.0, c).is_none());
        assert!(!s.set_coefficient(c));
        assert_eq!(state(&s), before);
    }
    assert!(s.set_target(-1.0));
    assert_eq!(s.step().to_bits(), (f32::MAX / 4.0).to_bits());
    assert!(s.set_coefficient(f32::from_bits(1)));
    assert_eq!(state(&s), [(f32::MAX / 4.0).to_bits(), (-1.0f32).to_bits(), 1]);
}

#[test]
fn settled_zero_retains_sign_until_snap() {
    let mut s = Smoother::new(-0.0, -0.0).unwrap();
    assert_eq!(state(&s), [0x80000000; 3]);
    assert!(s.set_target(0.0));
    assert!(s.is_settled());
    assert_eq!(s.step().to_bits(), 0x80000000);
    s.snap();
    assert_eq!(state(&s), [0, 0, 0x80000000]);
    assert!(s.set_target(9.0));
    assert!(!s.is_settled());
    assert_eq!(s.step().to_bits(), 9.0f32.to_bits());
    assert!(s.set_target(-0.0));
    assert_eq!(s.step().to_bits(), 0x80000000);
}

#[test]
fn one_rounding_per_operation_and_no_advance_on_reads() {
    let mut s = Smoother::new(-2.3, 0.63).unwrap();
    assert!(s.is_settled());
    assert!(s.set_target(0.17));
    // Regenerate with Python struct.pack/unpack('f') on each literal and
    // each subtraction, multiplication and addition in ADR 0001.
    let mut prior = (-2.3f32).to_bits();
    for expected in [0xbfb16bba, 0xbf4f72a3, 0xbee52dee, 0xbe605b41, 0xbd99deb4, 0x3c7f0c90] {
        for _ in 0..3 {
            assert!(!s.is_settled());
            assert_eq!(state(&s), [prior, 0.17f32.to_bits(), 0.63f32.to_bits()]);
        }
        assert_eq!(s.step().to_bits(), expected);
        prior = expected;
    }
    assert!(s.set_target(-s.value()));
    assert!(s.set_coefficient(0.5));
    assert_eq!(s.step().to_bits(), 0);
    assert!(!s.is_settled());
    s.snap();
    assert_eq!(s.value().to_bits(), prior | 0x80000000);
    assert!(s.is_settled());
}

#[test]
fn inclusive_distance_and_stalled_rounding() {
    for (initial, target, expected) in [
        (2e-6, -0.0, -0.0),
        (2e-6f32.next_up(), 0.0, 1e-6f32.next_up()),
        (-1.0 - 32.0 * f32::EPSILON, -1.0, -1.0),
        (-1.0 - 34.0 * f32::EPSILON, -1.0, -1.0 - 17.0 * f32::EPSILON),
    ] {
        let mut s = Smoother::new(initial, 0.5).unwrap();
        assert!(s.set_target(target));
        assert_eq!(s.step().to_bits(), expected.to_bits());
        assert_eq!(s.is_settled(), expected == target);
    }
    let mut stalled = Smoother::new(1.0, 1.0f32.next_down()).unwrap();
    assert!(stalled.set_target(0.75));
    assert_eq!(stalled.step().to_bits(), 0.75f32.to_bits());
    assert!(stalled.is_settled());
}
