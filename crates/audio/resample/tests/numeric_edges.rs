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

#[test]
fn stored_interpolation_envelope() {
    let (mut a, mut b) = ([0.; TABLE_LEN], [0.; TABLE_LEN]);
    let _ = SincTable::prepare(&mut a, &mut b);
    let peak = |slice: &[f32]| {
        assert!(slice.iter().all(|x| x.is_finite()));
        f64::from(slice.iter().map(|x| x.abs()).fold(0., f32::max))
    };
    let bound: f64 = (0..ZERO_CROSSINGS)
        .map(|j| {
            let start = j * PHASES;
            peak(&a[start..=start + PHASES]) + peak(&b[start..start + PHASES])
        })
        .sum();
    assert!(bound < 1.58, "{bound}");
}

#[test]
fn faults_respect_requested_channels_and_precedence() {
    use ReadStatus::*;
    let (mut a, mut b) = ([0.; TABLE_LEN], [0.; TABLE_LEN]);
    let t = SincTable::prepare(&mut a, &mut b);
    let mut bad = [0.; 64];
    bad[31] = f32::from_bits(0xff80_0001);
    let good = [0.25; 64];
    let huge = [f32::MAX; 64];
    let lanes: [&[f32]; 3] = [&good, &huge, &bad];
    let src = Planar(&lanes);
    let mut out = [9.; 4];
    assert_eq!(read_frame_with_status(&t, &src, 32., 2., &mut out[..1]), Finite);
    let expected = read(&t, &good, 32., 2.);
    assert_eq!(read_frame_with_status(&t, &src, 32., 2., &mut out[..2]), ArithmeticOverflow);
    assert_eq!(out[1].to_bits(), 0x7fc0_0000);
    assert_eq!(read_frame_with_status(&t, &src, 32., 2., &mut out), InputNonfinite);
    assert_eq!(out.map(f32::to_bits), [expected.to_bits(), 0x7fc0_0000, 0x7fc0_0000, 0]);
    // The neighbor at 31 has coefficient zero but is still read.
    assert_eq!(read_frame_with_status(&t, &src, 32., 1., &mut out), InputNonfinite);
    assert_eq!(out.map(f32::to_bits), [0.25_f32.to_bits(), f32::MAX.to_bits(), 0x7fc0_0000, 0]);
    for (x, q) in [(f64::NAN, 1.), (32., 0.), (32., MAX_RATE.next_up())] {
        out.fill(9.);
        assert_eq!(read_frame_with_status(&t, &src, x, q, &mut out), Finite);
        assert_eq!(out.map(f32::to_bits), [0; 4]);
    }
    assert_eq!(read_frame_with_status(&t, &src, 32., 1., &mut []), Finite);
}

#[test]
fn sufficient_peak_and_partitions_preserve_bits() {
    let (mut a, mut b) = ([0.; TABLE_LEN], [0.; TABLE_LEN]);
    let t = SincTable::prepare(&mut a, &mut b);
    let peak = f32::MAX / 128.;
    let alternating: [f32; 2048] = core::array::from_fn(|i| if i % 2 == 0 { peak } else { -peak });
    let constant = [peak; 2048];
    let lanes: [&[f32]; 3] = [&alternating, &constant, &alternating];
    for x in [0.25, 1024., 1024.125, 1024.37, MAX_POSITION, -MAX_POSITION] {
        for q in [1., 48000. / 44100., 2., MAX_RATE.next_down(), MAX_RATE] {
            let mut reference = [0.; 3];
            read_frame(&t, &Planar(&lanes), x, q, &mut reference);
            assert!(reference.iter().all(|y| y.is_finite()));
            for split in 0..=3 {
                let mut out = [0.; 3];
                for range in [0..split, split..3] {
                    let status = read_frame_with_status(&t, &Planar(&lanes[range.clone()]), x, q, &mut out[range]);
                    assert_eq!(status, ReadStatus::Finite);
                }
                assert_eq!(out.map(f32::to_bits), reference.map(f32::to_bits));
            }
        }
    }
}

#[test]
fn distinguish_infinite_source_from_negative_overflow() {
    let (mut a, mut b) = ([0.; TABLE_LEN], [0.; TABLE_LEN]);
    let t = SincTable::prepare(&mut a, &mut b);
    for input in [f32::INFINITY, f32::NEG_INFINITY] {
        let mut lane = [0.; 64];
        lane[32] = input;
        let mut out = [0.];
        assert_eq!(read_frame_with_status(&t, &Planar(&[&lane]), 32., 1., &mut out), ReadStatus::InputNonfinite);
        assert_eq!(out[0].to_bits(), 0x7fc0_0000);
    }
    let lane = [-f32::MAX; 64];
    assert_eq!(read(&t, &lane, 32., 2.), f32::NEG_INFINITY);
    let mut out = [0.];
    assert_eq!(read_frame_with_status(&t, &Planar(&[&lane]), 32., 2., &mut out), ReadStatus::ArithmeticOverflow);
    assert_eq!(out[0].to_bits(), 0x7fc0_0000);
}
