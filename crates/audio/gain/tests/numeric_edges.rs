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

#[test]
fn ingress_preserves_settings_and_distinguishes_raw_fallbacks() {
    for p in [-1., -0., 0., f32::from_bits(1), 1.] {
        assert_eq!(checked_pan_position(p).unwrap().to_bits(), p.to_bits());
    }
    for p in [(-1_f32).next_down(), 1_f32.next_up(), f32::NAN, f32::from_bits(0x7f80_0001), f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(checked_pan_position(p), None);
    }
    for db in [f64::MIN, -144., -0., 0., f64::from_bits(1), 201., f64::MAX] {
        assert_eq!(checked_level_db(db).unwrap().to_bits(), db.to_bits());
    }
    for db in [f64::NEG_INFINITY, f64::INFINITY, f64::NAN, f64::from_bits(0x7ff0_0000_0000_0001)] {
        assert_eq!(checked_level_db(db), None);
    }
    assert_eq!(pan_gains(f32::NAN, -3.), pan_gains(0., -3.));
    assert_eq!(db_to_gain_f64(f64::NAN, 24.).to_bits(), 0);
    assert_eq!(db_to_gain_f64_unrounded(1000., 201.), db_to_gain_f64_unrounded(201., 201.));
    assert!(db_to_gain_f64_unrounded(1000., 201.) > db_to_gain_f64_unrounded(1000., 200.));
}
