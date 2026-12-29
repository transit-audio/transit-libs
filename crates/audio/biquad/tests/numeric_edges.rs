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

#[test]
fn observe_cleanup_once_per_frame() {
    let check = |b: [f32; 3], x: f32, expected| {
        let mut filter = Biquad::new(Coefficients::new(b, [0.; 2]).unwrap());
        let report = filter.process_block_with_report(&mut [x]);
        assert_eq!((report.input_nonfinite, report.arithmetic_nonfinite, report.tiny_flush), expected);
    };
    check([1., 0., 0.], -0., (0, 0, 0));
    check([1., 1e-25, -1e-25], 1., (0, 0, 1));
    check([1., 1e-25_f32.next_up(), 0.], 1., (0, 0, 0));
    check([1., f32::MAX, 1e-30], 2., (0, 1, 1));
    check([1., f32::MAX, -f32::MAX], 2., (0, 1, 0));
    check([f32::MAX, 1e-30, 1e-30], 2., (0, 1, 0));
    for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        check([1., 1., 1.], x, (1, 0, 0));
    }
}

#[test]
fn partitions_preserve_state_and_ringing_tail() {
    let c = Coefficients::new([1., 0.25, -0.5], [-0.25, 0.125]).unwrap();
    let mut input = [0.; 128];
    input[..8].copy_from_slice(&[0., -0., 1., 0.5, f32::NAN, f32::INFINITY, 0., 1.]);
    let mut reference = Biquad::new(c);
    let expected = input.map(|x| reference.process_sample(x).to_bits());
    for split in 0..=input.len() {
        let mut filter = Biquad::new(c);
        let mut y = input;
        let a = filter.process_block_with_report(&mut y[..split]);
        let b = filter.process_block_with_report(&mut y[split..]);
        assert_eq!(a.input_nonfinite + b.input_nonfinite, 2);
        assert_eq!(a.arithmetic_nonfinite + b.arithmetic_nonfinite, 0);
        assert!(a.tiny_flush + b.tiny_flush > 0);
        assert_eq!(y.map(f32::to_bits), expected);
        assert_eq!(filter.state().map(f32::to_bits), reference.state().map(f32::to_bits));
    }
}
