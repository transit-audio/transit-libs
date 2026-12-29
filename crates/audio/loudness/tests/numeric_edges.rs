use transit_audio_loudness::*;
#[test]
fn excluded_samples_advance_both_windows() {
    for x in [f32::NAN, f32::from_bits(0x7f800001), f32::INFINITY, f32::NEG_INFINITY] {
        let mut log = [0.; 1];
        let mut exact = ExactIntegrated::new(1000, [1.], &mut log).unwrap();
        let mut live = Integrated::new(1000, [1.]).unwrap();
        for k in 0..400 {
            let frame = [if k % 2 == 0 { x } else { 1. }];
            exact.push(&frame).unwrap();
            live.push(&frame);
        }
        let level = exact.finish().unwrap().unwrap();
        assert_eq!(live.integrated_lufs(), Some(level));
        assert_eq!(log, [0.5]);
    }
}

#[test]
fn bad_lane_keeps_other_lanes_energy_and_frame_time() {
    for x in [f32::NAN, f32::from_bits(0x7f80_0001), f32::INFINITY, f32::NEG_INFINITY] {
        let mut log = [0.; 1];
        let weights = [1., 0.5];
        let mut exact = ExactIntegrated::new(1000, weights, &mut log).unwrap();
        let mut live = Integrated::new(1000, weights).unwrap();
        for k in 0..400 {
            let frame = if k % 2 == 0 { [x, 1.] } else { [0.5, x] };
            exact.push(&frame).unwrap();
            live.push(&frame);
        }
        let level = exact.finish().unwrap().unwrap();
        assert_eq!(live.integrated_lufs(), Some(level));
        assert_eq!(log, [0.375]);
    }
}

#[test]
fn observations_preserve_partial_steps_and_include_excluded_lanes() {
    let weights = [1., 0., 0.5];
    let mut live = Integrated::new(1000, weights).unwrap();
    let mut reference = Integrated::new(1000, weights).unwrap();
    let (mut a, mut b) = ([0.; 4], [0.; 4]);
    let mut exact = ExactIntegrated::new(1000, weights, &mut a).unwrap();
    let mut raw = ExactIntegrated::new(1000, weights, &mut b).unwrap();
    for i in 0..731 {
        if i == 115 {
            live.reset();
            reference.reset();
        }
        let bad = i % 3 == 0;
        let frame = [if bad { f32::INFINITY } else { 0.25 }, f32::NAN, 0.5];
        let count = 1 + usize::from(bad);
        assert_eq!(live.push_with_report(&frame), count);
        reference.push(&frame);
        assert_eq!(exact.push_with_report(&frame), (count, raw.push(&frame)));
        if i % 37 == 0 {
            assert_eq!(live.gated_blocks(), reference.gated_blocks());
            assert_eq!(live.integrated_lufs().map(f32::to_bits), reference.integrated_lufs().map(f32::to_bits));
        }
    }
    assert_eq!(exact.finish().unwrap().map(f32::to_bits), raw.finish().unwrap().map(f32::to_bits));
    assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits));
}

#[test]
fn terminal_storage_exhaustion_does_not_hide_offered_inputs() {
    let mut m = ExactIntegrated::new(1000, [1., 0.], &mut []).unwrap();
    for _ in 0..399 {
        m.push(&[1., 0.]).unwrap();
    }
    assert_eq!(m.push_with_report(&[1., f32::NAN]), (1, Err(CapacityExceeded)));
    assert_eq!(m.push_with_report(&[f32::NAN, f32::INFINITY]), (2, Err(CapacityExceeded)));
    assert_eq!(m.finish(), Err(CapacityExceeded));
}
