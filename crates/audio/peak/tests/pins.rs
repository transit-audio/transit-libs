use transit_audio_peak::sample_peak;

fn check(samples: &[f32]) {
    let mut expected = 0.0f64;
    for &x in samples {
        if x.is_finite() {
            expected = expected.max(f64::from(x).abs());
        }
    }
    assert_eq!(sample_peak(samples).to_bits(), (expected as f32).to_bits());
}

#[test]
fn silence_invalid_and_headroom() {
    for samples in [&[][..], &[-0.0, 0.0], &[f32::NAN, f32::NEG_INFINITY, f32::INFINITY]] {
        assert_eq!(sample_peak(samples).to_bits(), 0);
    }
    assert_eq!(sample_peak(&[f32::from_bits(0x8000_0001)]).to_bits(), 1);
    assert_eq!(sample_peak(&[1.0, -2.0, f32::INFINITY]), 2.0);
    assert_eq!(sample_peak(&[-f32::MAX, f32::NAN]), f32::MAX);
}

#[test]
fn all_exponents_and_signs() {
    for field in 0..512 {
        for mantissa in [0, 1, 0x3f_ffff, 0x40_0000, 0x7f_ffff] {
            let sample = f32::from_bits((field << 23) | mantissa);
            check(&[sample]);
            check(&[0.125, sample, -0.5]);
        }
    }
}

#[test]
fn offsets_tails_and_partitions() {
    let data: [f32; 521] = core::array::from_fn(|i| f32::from_bits((i as u32).wrapping_mul(0x9e37_79b9)));
    for offset in 0..8 {
        for length in 0..=513 {
            let block = &data[offset..offset + length];
            check(block);
            let (left, right) = block.split_at(length / 3);
            assert_eq!(sample_peak(block).to_bits(), sample_peak(left).max(sample_peak(right)).to_bits());
        }
    }
}
