use transit_audio_biquad::*;
#[test]
fn independent_memories_and_reset() {
    let mut b = Biquad::new(Coefficients::new([1., f32::MAX, 0.5], [0.; 2]).unwrap());
    assert_eq!(b.process_sample(2.), 2.);
    assert_eq!(b.state(), [0., 1.]);
    assert_eq!(b.process_sample(0.), 0.);
    assert_eq!(b.process_sample(0.), 1.);
    b.set_coefficients(Coefficients::new([1., 0., 0.], [-2., 0.]).unwrap());
    assert_eq!(b.process_sample(1.), 1.);
    for k in 1..=127 {
        assert_eq!(b.process_sample(0.), f32::from_bits((127 + k) << 23));
    }
    assert_eq!(b.state(), [0.; 2]);
    assert_eq!(b.process_sample(1.), 1.);
    b.reset();
    assert_eq!(b.process_sample(0.), 0.);
}
