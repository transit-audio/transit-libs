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
