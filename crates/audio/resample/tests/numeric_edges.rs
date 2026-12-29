use transit_audio_resample::*;
#[test]
fn extreme_coordinates_and_amplitudes() {
    let (mut a, mut b) = ([0.; TABLE_LEN], [0.; TABLE_LEN]);
    let t = SincTable::prepare(&mut a, &mut b);
    for (x, q) in [(31.5, 1.), (32., 2.)] {
        assert_eq!(read(&t, &[f32::MAX; 64], x, q), f32::INFINITY);
    }
    for x in [MAX_POSITION, MAX_POSITION.next_down(), 16., 512., 512.0_f64.next_down(), 0.] {
        for x in [x, -x] {
            for q in [f64::from_bits(1), 1., 1.0_f64.next_up(), 2., 4., 8., 16., MAX_RATE.next_down(), MAX_RATE] {
                assert!(accepts(x, q));
                let source = [1.; 32];
                let mut pair = [0.; 2];
                read_frame(&t, &Planar(&[&source, &source]), x, q, &mut pair);
                let y = read(&t, &source, x, q);
                assert!(y.is_finite());
                assert_eq!(pair, [y, y]);
                if x.abs() > 1024. {
                    assert_eq!(y, 0.);
                }
            }
        }
    }
}
