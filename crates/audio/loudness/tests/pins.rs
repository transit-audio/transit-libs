//! Independent consumer fixtures from ADR 0001. To regenerate expected
//! LUFS bits, use Python decimal with precision 70 on each stated energy E.
//! Compute Decimal("-.691") + 10 * Decimal(E).log10(), then use struct
//! pack('f') and unpack('I') for the final rounding and bit interpretation.
//! Each pin requires zero bit error. No platform log is needed at test time.
use transit_audio_loudness::Integrated;

fn feed<const N: usize>(m: &mut Integrated<N>, frame: [f32; N], count: usize) {
    for _ in 0..count {
        m.push(&frame);
    }
}

fn check<const N: usize>(m: &Integrated<N>, count: u64, expected: Option<u32>) {
    for _ in 0..2 {
        assert_eq!(m.gated_blocks(), count);
        assert_eq!(m.integrated_lufs().map(f32::to_bits), expected);
    }
}

#[test]
fn configuration_boundaries() {
    assert!(Integrated::new(1000, []).is_none());
    assert!(Integrated::new(1000, [1.; 65]).is_none());
    assert!(Integrated::new(1_536_000, [f32::MAX; 64]).is_some());
    for rate in [0, 999, 1_536_001, u32::MAX] {
        assert!(Integrated::new(rate, [1.]).is_none());
    }
    for bad in [-f32::from_bits(1), -1., f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(Integrated::new(1000, [1., bad]).is_none());
    }
    let mut muted = Integrated::new(1000, [0., -0.]).unwrap();
    feed(&mut muted, [f32::MAX, f32::MIN], 400);
    check(&muted, 0, None);
}

#[test]
fn rounded_stride_and_full_reset() {
    for (rate, n) in [(1000, 100), (1004, 100), (1005, 101), (1009, 101), (44100, 4410)] {
        let mut m = Integrated::new(rate, [0.5]).unwrap();
        feed(&mut m, [2.], 4 * n - 1);
        check(&m, 0, None);
        m.push(&[2.]);
        check(&m, 1, Some(0x40146f69)); // E = 2
        feed(&mut m, [2.], n - 1);
        check(&m, 1, Some(0x40146f69));
        m.push(&[2.]);
        check(&m, 2, Some(0x40146f69));
        feed(&mut m, [3.], n / 2);
        m.reset();
        check(&m, 0, None);
        feed(&mut m, [-1.], 4 * n - 1);
        check(&m, 0, None);
        m.push(&[-1.]);
        check(&m, 1, Some(0xc06ce219)); // E = 0.5
    }
}

#[test]
fn energy_weights_and_missing_samples() {
    let mut m = Integrated::new(1000, [0.25, 2., 0.]).unwrap();
    for _ in 0..100 {
        for frame in [[2., 1., f32::MAX], [f32::NAN, -1., 1.], [f32::INFINITY, -0., 2.], [f32::NEG_INFINITY, f32::NAN, 3.]] {
            m.push(&frame);
        }
    }
    // E = 0.25 * 4/4 + 2 * 2/4, counting all frames.
    check(&m, 1, Some(0x3e8e6324));
    m.reset();
    feed(&mut m, [0., -0., 0.], 400);
    feed(&mut m, [f32::NAN, f32::NEG_INFINITY, 1.], 400);
    check(&m, 0, None);
}

#[test]
fn widen_before_squaring() {
    // E = (2^70)^2 * 2^-140 = 1. The square would overflow binary32.
    let mut m = Integrated::new(1000, [f32::from_bits(1 << 9)]).unwrap();
    feed(&mut m, [f32::from_bits((127 + 70) << 23)], 400);
    check(&m, 1, Some(0xbf30e560));
}

#[test]
fn strict_absolute_gate_after_narrowing() {
    // Search neighboring f32 values of 10^((-70 + .691)/20).
    // E = x*x. The middle sample rounds to exactly -70 LUFS.
    for (bits, result) in [(0x39b385d9, None), (0x39b385e3, None), (0x39b385e4, Some(0xc28bffff))] {
        let mut m = Integrated::new(1000, [1.]).unwrap();
        feed(&mut m, [f32::from_bits(bits)], 400);
        check(&m, u64::from(result.is_some()), result);
    }
}

#[test]
fn relative_gate_compares_bin_center_strictly() {
    // Two windows [a,0,0,0] and [0,0,0,b] have energies a²/4 and b²/4.
    // The quiet block is near -30.01 LUFS, in bin 799. Solve for b
    // with LUFS((a²+b²)/8) = center + 10, then scan adjacent floats.
    // In the first case the gate is one ULP below center (both pass).
    // At equality only b survives despite a's actual LUFS being higher.
    for (b, expected) in [(0x3e98621d, 0xc1a03333), (0x3e98621e, 0xc189e7f1)] {
        let mut m = Integrated::new(1000, [1.]).unwrap();
        feed(&mut m, [f32::from_bits(0x3d8c1748)], 100);
        feed(&mut m, [0.], 300);
        feed(&mut m, [f32::from_bits(b)], 100);
        check(&m, 2, Some(expected));
    }
}

#[test]
fn last_bin_clamps_index_but_retains_energy() {
    // E = 34² passes at the last center (19.975). At E = 35² even
    // that center falls below the relative gate. Both pass absolute.
    for (x, result) in [(34., Some(0x41ef8235)), (35., None), (f32::MAX, None)] {
        let mut m = Integrated::new(1000, [1.]).unwrap();
        feed(&mut m, [x], 400);
        check(&m, 1, result);
    }
}

#[test]
fn window_expiry_and_long_stream() {
    let mut m = Integrated::new(1000, [1.]).unwrap();
    feed(&mut m, [1.], 400);
    feed(&mut m, [0.], 100);
    feed(&mut m, [0.], 100);
    check(&m, 3, Some(0xbff85e9d)); // mean of 1, 3/4 and 1/2
    feed(&mut m, [0.], 200);
    check(&m, 4, Some(0xc02edc5d)); // mean of 1, 3/4, 1/2 and 1/4
    m.reset();
    for _ in 0..1000 {
        feed(&mut m, [1.], 100);
        feed(&mut m, [0.], 300);
    }
    check(&m, 3997, Some(0xc0d6c56d)); // E = 1/4 in every window
}

fn padding(i: usize) -> f32 {
    let values = [f32::MAX, f32::MIN, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.];
    values[i % values.len()]
}

#[test]
fn the_smallest_positive_weight_is_active_at_every_lane() {
    // E = 2^-149 * (2^74)^2 = 1/2. A normal-weight mono control
    // reaches the same energy without relying on subnormal arithmetic.
    let mut mono = Integrated::new(1_000, [0.5]).unwrap();
    feed(&mut mono, [1.], 400);
    check(&mono, 1, Some(0xc06ce219));
    for lane in 0..64 {
        let mut weights = core::array::from_fn(|i| if i % 2 == 0 { -0. } else { 0. });
        weights[lane] = f32::from_bits(1);
        let mut meter = Integrated::<64>::new(1_000, weights).unwrap();
        for i in 0..400 {
            let mut frame = core::array::from_fn(|j| padding(i + j));
            frame[lane] = f32::from_bits((127 + 74) << 23);
            meter.push(&frame);
        }
        assert_eq!(meter.gated_blocks(), mono.gated_blocks(), "lane {lane}");
        assert_eq!(meter.integrated_lufs().map(f32::to_bits), mono.integrated_lufs().map(f32::to_bits), "lane {lane}");
    }
}

#[test]
fn changing_sparse_layouts_match_full_width_with_silent_inputs() {
    // The control always accumulates all 16 lanes. Replace the excluded
    // samples with zero before they reach it, retaining channel order.
    let dense = core::array::from_fn(|i| if i % 2 == 0 { 1.41 } else { 0.25 });
    let mut meter = Integrated::<16>::new(1_005, dense).unwrap();
    for end in [16, 3, 0, 12, 2, 16] {
        let active = |i: usize| i < end && (i == 0 || i + 1 == end || i % 4 == 1);
        let weights = core::array::from_fn(|i| {
            if active(i) {
                dense[i]
            } else if i % 2 == 0 {
                -0.
            } else {
                0.
            }
        });
        assert!(meter.reset_with_weights(weights));
        check(&meter, 0, None);
        let mut control = Integrated::new(1_005, dense).unwrap();
        // Leave a partial 101-frame step at rejection and at each change.
        for i in 1..=853 {
            let frame = core::array::from_fn(|j| {
                if !active(j) {
                    padding(i + j)
                } else if (i + j) % 23 == 0 {
                    f32::NAN
                } else {
                    ((i * 5 + j * 13) % 97) as f32 / 128.
                }
            });
            meter.push(&frame);
            control.push(&core::array::from_fn(|j| if active(j) { frame[j] } else { 0. }));
            if i == 447 {
                let mut invalid = [0.; 16];
                invalid[0] = -1.;
                assert!(!meter.reset_with_weights(invalid));
            }
            assert_eq!(meter.gated_blocks(), control.gated_blocks(), "end {end}, frame {i}");
            if i % 101 == 0 || i == 447 || i == 853 {
                assert_eq!(meter.integrated_lufs().map(f32::to_bits), control.integrated_lufs().map(f32::to_bits), "end {end}, frame {i}");
            }
        }
        assert_eq!(meter.integrated_lufs().is_some(), end != 0);
    }
}
