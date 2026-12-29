use transit_audio_pcm::{ByteOrder::*, ChannelReport, DecodeError::*, Encoding::*, decode_interleaved as decode};

#[test]
fn narrow_at_exact_midpoints() {
    // Halfway to 2^128, halfway to the smallest subnormal, and the first two ties above 1.
    const LIMIT: u64 = 0x47ef_ffff_f000_0000;
    const HALF: u64 = 0x3690_0000_0000_0000;
    for (raw, bits) in [
        (0, 0),
        (1, 0),
        (HALF - 1, 0),
        (HALF, 0),
        (HALF + 1, 1),
        (0x3ff0_0000_0000_0001, 0x3f80_0000),
        (0x3ff0_0000_1000_0000, 0x3f80_0000),
        (0x3ff0_0000_3000_0000, 0x3f80_0002),
        (LIMIT - 1, 0x7f7f_ffff),
        (LIMIT, 0x7f80_0000),
        (LIMIT + 1, 0x7f80_0000),
        (f64::MAX.to_bits(), 0x7f80_0000),
    ] {
        for sign in [0_u32, 1 << 31] {
            let word = raw | (u64::from(sign) << 32);
            for (order, bytes) in [(Little, word.to_le_bytes()), (Big, word.to_be_bytes())] {
                let mut r = [ChannelReport::default()];
                let mut out = [9.; 2];
                assert_eq!(decode(&bytes, Float64(order), 1, 7, &mut out, &mut r), Ok(1));
                assert_eq!(out[0].to_bits(), bits | sign);
                assert_eq!(out[1], 9.);
                assert_eq!(r[0].max_finite.unwrap().to_bits(), raw);
                assert_eq!(r[0].first_over_one_frame, (raw > 1_f64.to_bits()).then_some(7));
                assert_eq!(r[0].finite_over_one, u64::from(raw > 1_f64.to_bits()));
                assert_eq!(r[0].source_nonfinite, 0);
                assert_eq!(r[0].narrowing_overflow, Some(u64::from(raw >= LIMIT)));
            }
        }
    }
}

#[test]
fn words_and_positions_survive_partitions() {
    let words =
        [2_f64.to_bits(), f64::INFINITY.to_bits(), 0x7ff0_0000_0000_0001, f64::NEG_INFINITY.to_bits(), f64::MAX.to_bits(), f64::NAN.to_bits()];
    let input = words.map(u64::to_be_bytes).concat();
    let mut full = [ChannelReport::default(); 2];
    let mut y = [0.; 6];
    let fmt = Float64(Big);
    assert_eq!(decode(&input, fmt, 2, 5, &mut y, &mut full), Ok(3));
    assert_eq!(full[0].first_over_one_frame, Some(5));
    assert_eq!(full[0].first_nonfinite_frame, Some(6));
    assert_eq!(full[1].source_nonfinite, 3);
    assert_eq!(full[1].max_finite, None);
    assert_eq!(full[1].narrowing_overflow, Some(0));
    for n in 0..=3 {
        let mut a = full;
        let mut b = full;
        let mut split = [0.; 6];
        assert_eq!(decode(&input[..16 * n], fmt, 2, 5, &mut split, &mut a), Ok(n));
        assert_eq!(decode(&input[16 * n..], fmt, 2, 5 + n as u64, &mut split[n * 2..], &mut b), Ok(3 - n));
        for (s, t) in split.into_iter().zip(y) {
            assert!(s.to_bits() == t.to_bits() || s.is_nan() && t.is_nan());
        }
        for ((x, z), f) in a.into_iter().zip(b).zip(full) {
            assert_eq!(x.examined + z.examined, f.examined);
            assert_eq!(x.source_nonfinite + z.source_nonfinite, f.source_nonfinite);
            assert_eq!(x.finite_over_one + z.finite_over_one, f.finite_over_one);
            assert_eq!(x.first_over_one_frame.or(z.first_over_one_frame), f.first_over_one_frame);
            assert_eq!(x.first_nonfinite_frame.or(z.first_nonfinite_frame), f.first_nonfinite_frame);
            assert_eq!(x.max_finite.into_iter().chain(z.max_finite).reduce(f64::max), f.max_finite);
            assert_eq!(x.narrowing_overflow.unwrap_or(0) + z.narrowing_overflow.unwrap_or(0), f.narrowing_overflow.unwrap());
        }
    }
    let words = [0xff80_0001_u32, 0x7fc0_1234, 0x8000_0000, 0x0000_0001, 0xff80_0000, 0x7f80_0000];
    for (order, input) in [(Big, words.map(u32::to_be_bytes).concat()), (Little, words.map(u32::to_le_bytes).concat())] {
        let mut r = [ChannelReport::default()];
        assert_eq!(decode(&input, Float32(order), 1, 0, &mut y, &mut r), Ok(6));
        assert_eq!(y.map(f32::to_bits), words);
        assert_eq!(r[0].source_nonfinite, 4);
        assert_eq!(r[0].narrowing_overflow, None);
    }
}

#[test]
fn padding_refusal_is_frame_atomic_even_across_spans() {
    for order in [Little, Big] {
        let mut bytes = [0; 36];
        bytes[17 - usize::from(order == Little) * 2] = 1;
        let fmt = Signed24 { order, valid_bits: 20 };
        for split in 0..=1 {
            let mut out = [7.; 12];
            let mut r = [ChannelReport::default(); 3];
            assert_eq!(decode(&bytes[..split * 9], fmt, 3, 8, &mut out, &mut r), Ok(split));
            let prior = r;
            assert_eq!(
                decode(&bytes[split * 9..], fmt, 3, 8 + split as u64, &mut out[split * 3..], &mut r),
                Err(Padding { delivered: 1 - split, frame: 9, channel: 2 })
            );
            assert_eq!(out[..3], [0.; 3]);
            assert_eq!(out[3..], [7.; 9]);
            for (x, y) in prior.into_iter().zip(r) {
                assert_eq!(x.examined + y.examined, 1);
            }
        }
    }
}

#[test]
fn integer_extrema_before_narrowing() {
    for order in [Little, Big] {
        for (width, fmt) in [
            (1, Signed8 { valid_bits: 8 }),
            (1, Offset8 { valid_bits: 8 }),
            (2, Signed16 { order, valid_bits: 16 }),
            (3, Signed24 { order, valid_bits: 24 }),
            (4, Signed32 { order, valid_bits: 32 }),
        ] {
            let mut b = vec![0; 2 * width];
            let msb = if order == Big { 0 } else { width - 1 };
            b[width..].fill(255);
            if !matches!(fmt, Offset8 { .. }) {
                b[msb] = 128;
                b[msb + width] = 127;
            }
            let mut out = [0.; 2];
            let mut reports = [ChannelReport::default(); 2];
            assert_eq!(decode(&b, fmt, 2, 0, &mut out, &mut reports), Ok(1));
            let high = 1. - 1. / ((1_u32 << (width * 8 - 1)) as f64);
            assert_eq!(out, [-1., high as f32]);
            assert_eq!(reports[1].max_finite, Some(high));
            assert_eq!(reports[0].max_finite, Some(1.));
            assert!(reports.iter().all(|r| r.finite_over_one == 0 && r.narrowing_overflow.is_none()));
        }
    }
}

#[test]
fn preflight_is_atomic_and_empty_success_clears() {
    let mut reports = [ChannelReport::default()];
    reports[0].observe_source(7, f64::NAN);
    let prior = reports;
    let mut y = [5.];
    let fmt = Float32(Big);
    for (format, len, n, first, err) in [
        (Signed8 { valid_bits: 0 }, 0, 1, 0, InvalidPrecision),
        (Offset8 { valid_bits: 9 }, 0, 1, 0, InvalidPrecision),
        (fmt, 4, 0, 0, InvalidChannels),
        (fmt, 4, 2, 0, ReportLength),
        (fmt, 3, 1, 0, PartialFrame),
        (fmt, 8, 1, 0, OutputTooShort),
        (fmt, 4, 1, u64::MAX, FrameOverflow),
    ] {
        assert_eq!(decode(&[0; 8][..len], format, n, first, &mut y, &mut reports), Err(err));
        assert_eq!(reports, prior);
        assert_eq!(y, [5.]);
    }
    assert_eq!(decode(&[], Float64(Big), 1, u64::MAX, &mut y, &mut reports), Ok(0));
    assert_eq!(reports, [ChannelReport::default()]);
}
