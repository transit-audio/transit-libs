use transit_audio_smoothing::Smoother;
#[test]
fn retarget_at_extreme_exponents() {
    let m = f32::MAX;
    for a in [m, m.next_down(), m / 2., -m, -m / 2., -0.] {
        for b in [m, -m, m / 2., -m / 2., m.next_down(), f32::from_bits(1), -0.] {
            for c in [0., f32::from_bits(1), 0.5, 0.5_f32.next_up(), 1.0_f32.next_down()] {
                let mut s = Smoother::new(a, c).unwrap();
                assert_eq!(s.set_target(b), (a - b).is_finite());
                for _ in 0..32 {
                    assert!(s.step().is_finite());
                }
                s.snap();
                assert!(s.is_settled());
            }
        }
    }
}
