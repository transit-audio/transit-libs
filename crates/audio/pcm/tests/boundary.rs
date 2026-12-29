use transit_audio_pcm::{SanitizeCounts, SanitizeError::*, sanitize_interleaved, sanitize_planar};

fn oracle(x: f32, limit: f32, c: &mut SanitizeCounts) -> u32 {
    if !x.is_finite() {
        c.nonfinite += 1;
        return 0;
    }
    let y = x.clamp(-1., 1.);
    c.clipped += usize::from(x != y);
    c.at_rail += usize::from(y.abs() == 1.);
    c.over_limit += usize::from(x.abs() > limit);
    y.to_bits()
}

#[test]
fn layouts_partitions_and_thresholds() {
    let mut words = vec![];
    for e in 0..256 {
        for m in [0, 1, 0x3fffff, 0x400000, 0x7fffff] {
            for s in [0, 1 << 31] {
                words.push(f32::from_bits(s | (e << 23) | m));
            }
        }
    }
    for limit in [-0., 0., f32::from_bits(1), 0.5, 1., 1.0_f32.next_up(), f32::MAX] {
        for n in [1, 2, 3, 8, 16] {
            let src = &words[..words.len() / n * n];
            let mut expected = vec![SanitizeCounts::default(); n];
            let values: Vec<_> = src.iter().enumerate().map(|(i, &x)| oracle(x, limit, &mut expected[i % n])).collect();
            let mut data = src.to_vec();
            let mut reports = vec![
                {
                    let mut r = SanitizeCounts::default();
                    r.nonfinite = usize::MAX;
                    r
                };
                n
            ];
            assert_eq!(sanitize_interleaved(&mut data, n, limit, &mut reports), Ok(src.len() / n));
            assert_eq!(reports, expected);
            assert!(data.iter().map(|x| x.to_bits()).eq(values.iter().copied()));
            let mut planes: Vec<Vec<_>> = (0..n).map(|j| src[j..].iter().step_by(n).copied().collect()).collect();
            let mut slices: Vec<_> = planes.iter_mut().map(Vec::as_mut_slice).collect();
            reports.fill(SanitizeCounts::default());
            assert_eq!(sanitize_planar(&mut slices, limit, &mut reports), Ok(src.len() / n));
            assert_eq!(reports, expected);
            for (j, plane) in planes.iter().enumerate() {
                assert!(plane.iter().map(|x| x.to_bits()).eq(values[j..].iter().step_by(n).copied()));
                let count = reports[j];
                let input = src[j..].iter().step_by(n);
                assert_eq!(count.at_rail - count.clipped, input.clone().filter(|x| x.abs() == 1.).count());
                assert_eq!(count.nonfinite + count.clipped, input.zip(plane).filter(|(a, b)| a.to_bits() != b.to_bits()).count());
                if limit == 1. {
                    assert_eq!(count.over_limit, count.clipped);
                }
            }
            let mut totals = vec![SanitizeCounts::default(); n];
            let mut parts = src.to_vec();
            for part in parts.chunks_mut(n * 7) {
                sanitize_interleaved(part, n, limit, &mut reports).unwrap();
                for (a, b) in totals.iter_mut().zip(&reports) {
                    a.nonfinite += b.nonfinite;
                    a.clipped += b.clipped;
                    a.over_limit += b.over_limit;
                    a.at_rail += b.at_rail;
                }
            }
            assert_eq!(parts, data);
            assert_eq!(totals, expected);
            sanitize_interleaved(&mut data, n, limit, &mut reports).unwrap();
            assert!(reports.iter().all(|r| r.nonfinite == 0 && r.clipped == 0));
            assert!(data.iter().map(|x| x.to_bits()).eq(values.iter().copied()));
        }
    }
}

#[test]
fn validate_before_any_write() {
    let old = [{
        let mut r = SanitizeCounts::default();
        r.nonfinite = 7;
        r
    }; 2];
    let mut reports = old;
    let mut x = [2., 3., 4.];
    let mut y = [-2.];
    for limit in [f32::NAN, f32::from_bits(0x7f800001), f32::INFINITY, f32::NEG_INFINITY, -f32::from_bits(1)] {
        assert_eq!(sanitize_interleaved(&mut x, 0, limit, &mut reports), Err(Limit));
        assert_eq!(sanitize_planar(&mut [&mut x, &mut y], limit, &mut reports), Err(Limit));
    }
    for n in [0, 1, usize::MAX] {
        assert_eq!(sanitize_interleaved(&mut x, n, 1., &mut reports), Err(Channels));
    }
    assert_eq!(sanitize_planar(&mut [], 1., &mut []), Err(Channels));
    assert_eq!(sanitize_planar(&mut [&mut x], 1., &mut reports), Err(Channels));
    assert_eq!(sanitize_planar(&mut [&mut x, &mut y], 1., &mut reports), Err(Shape));
    assert_eq!(sanitize_interleaved(&mut x, 2, 1., &mut reports), Err(Shape));
    assert_eq!(x, [2., 3., 4.]);
    assert_eq!(y, [-2.]);
    assert_eq!(reports, old);
    assert_eq!(sanitize_interleaved(&mut [], 2, 1., &mut reports), Ok(0));
    assert_eq!(reports, [SanitizeCounts::default(); 2]);
    reports = old;
    assert_eq!(sanitize_planar(&mut [&mut [], &mut []], 1., &mut reports), Ok(0));
    assert_eq!(reports, [SanitizeCounts::default(); 2]);
}

#[test]
fn tiles_and_channel_tails() {
    let mut state = 0x5a17_d12bu32;
    for n in [1, 2, 3, 4, 5, 6, 7, 8, 9, 15, 16, 17] {
        for frames in [0, 1, 3, 63, 64, 65, 255, 256, 257, 65_536 / n - 1, 65_536 / n, 65_536 / n + 1, 65_537] {
            let mut samples: Vec<_> = (0..frames * n)
                .map(|i| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    match i % 7 {
                        0 => f32::from_bits(0x7f80_0001),
                        1 => -1.,
                        2 => f32::MAX,
                        _ => f32::from_bits(state),
                    }
                })
                .collect();
            let limit = if frames % 2 == 0 { 1. } else { 0.75 };
            let mut expected = vec![SanitizeCounts::default(); n];
            let bits: Vec<_> = samples.iter().enumerate().map(|(i, &s)| oracle(s, limit, &mut expected[i % n])).collect();
            let mut actual = vec![
                {
                    let mut r = SanitizeCounts::default();
                    r.clipped = usize::MAX;
                    r
                };
                n
            ];
            assert_eq!(sanitize_interleaved(&mut samples, n, limit, &mut actual), Ok(frames));
            assert_eq!(actual, expected);
            assert!(samples.iter().map(|x| x.to_bits()).eq(bits));
        }
    }
}

#[test]
fn long_contiguous_counts_do_not_wrap() {
    let mut data = vec![f32::INFINITY; 131_073];
    let mut counts = [SanitizeCounts::default()];
    assert_eq!(sanitize_planar(&mut [&mut data], f32::MAX, &mut counts), Ok(131_073));
    assert_eq!(counts[0], {
        let mut r = SanitizeCounts::default();
        r.nonfinite = data.len();
        r
    });
    assert!(data.iter().all(|x| x.to_bits() == 0));
}

#[test]
fn last_plane_must_match_even_when_first_pair_agrees() {
    let mut left = [2., 3.];
    let mut right = [-2., -3.];
    let mut last = [f32::INFINITY];
    let old = [{
        let mut r = SanitizeCounts::default();
        r.clipped = 17;
        r
    }; 3];
    let mut reports = old;
    assert_eq!(sanitize_planar(&mut [&mut left, &mut right, &mut last], 1., &mut reports), Err(Shape));
    assert_eq!(left, [2., 3.]);
    assert_eq!(right, [-2., -3.]);
    assert_eq!(last, [f32::INFINITY]);
    assert_eq!(reports, old);
}
