use transit_audio_gain::*;

#[test]
fn setup_preserves_parameters_and_raw_evaluation() {
    for cap in [-0., 12., 24., 48., 200.] {
        assert_eq!(checked_cap(cap).unwrap().to_bits(), cap.to_bits());
    }
    for cap in [f64::NAN, f64::from_bits(0x7ff0_0000_0000_0001), f64::INFINITY, f64::NEG_INFINITY, 200.0_f64.next_up()] {
        assert_eq!(checked_cap(cap), None);
    }
    assert_eq!(db_to_gain_f64(f64::from(f32::MAX), f64::NAN), f32::INFINITY);
    for law in [-0., 0., -3., -4.5, -6.] {
        assert_eq!(checked_pan_law(law).unwrap().to_bits(), law.to_bits());
    }
    for law in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -3.0_f32.next_up(), f32::MAX] {
        assert_eq!(checked_pan_law(law), None);
    }
    assert_eq!(pan_gains(0., f32::MAX), (f32::INFINITY, f32::INFINITY));
}
