use transit_midi_clock::{Estimator, Refusal, Settings, Snapshot, Support, Trigger};

fn start() -> Estimator {
    Estimator::new(
        1,
        Settings::new(12, 1_250_000, Some(Trigger { residual_ns: 3_000_000, fraction: 16384, growth: 16384, consistency: 16384 })).unwrap(),
    )
}

#[test]
fn fractional_timeout_and_ordinal_fit() {
    let mut c = Estimator::new(1, Settings::new(12, 1, None).unwrap());
    for (i, t) in [0, 20_000_000, 41_000_001, 60_000_000].into_iter().enumerate() {
        c.pulse(1, i as u64, t).unwrap();
    }
    let s = c.snapshot();
    // All-pairs p/q = 20,100,000.1. Last two endpoints alone give 20 ms.
    assert_eq!(s.diagnostic_fit().unwrap().p, 402_000_002);
    assert_eq!(s.retained_intervals(), 3);
    assert!(!s.lost(60_000_000 + 482_400_002));
    assert!(s.lost(60_000_000 + 482_400_003));
}

#[test]
fn admission_and_exact_deadline() {
    let mut c = start();
    assert_eq!(c.snapshot().age(0), None);
    let t = u64::MAX - 520_000_001;
    c.pulse(1, 0, t).unwrap();
    c.pulse(1, 1, t + 20_000_000).unwrap();
    let v = c.snapshot();
    assert_eq!(v.age(0), Some((0, true)));
    assert_eq!(v.bpm(t + 500_000_000), Some(125.0));
    assert_eq!(v.advance(t, 1, 20_000_000_000), None);
    let t_query = t + 20_000_000;
    assert_eq!(v.advance(t_query, 1, 20_000_000_000), Some(((1u128 << 70) + 12) / 25));
    assert!(v.lost(t + 500_000_001));
    assert_eq!(v.advance(t_query, 2, 1), None);
    assert_eq!(v.advance(t_query, 0, 1), None);
    assert_eq!(v.advance(t_query, 1, (1 << 40) + 1), None);
    assert_eq!(Snapshot::from_words(v.words()), Some(v));
    for (i, x) in [(11, u64::MAX), (5, 0), (8, 0), (7, u64::MAX), (6, 0)] {
        let mut bad = v.words();
        bad[i] = x;
        assert_eq!(Snapshot::from_words(bad), None);
    }
}

#[test]
fn gap_rollback_and_reset() {
    let mut c = start();
    c.pulse(1, 0, 0).unwrap();
    c.pulse(1, 1, 20_000_000).unwrap();
    c.pulse(1, 2, 19_999_999).unwrap();
    assert!(c.snapshot().events().rollback);
    assert_eq!(c.snapshot().rollback_count(), 1);
    c.pulse(1, 3, 60_000_000).unwrap();
    assert_eq!(c.snapshot().bpm(60_000_000), Some(125.0));
    assert_eq!(c.snapshot().serial_span(), 3);
    assert_eq!(c.snapshot().current_support(60_000_000), Some(Support { intervals: 2, window: 12, bridged: true }));
    c.pulse(1, 259, 61_000_000).unwrap();
    assert!(c.snapshot().events().span_eviction);
    assert!(c.snapshot().events().known_gap);
    assert_eq!(c.snapshot().points(), 1);
    c.pulse(1, u64::MAX, 70_000_000).unwrap();
    let end = c.snapshot();
    assert_eq!(c.pulse(1, 0, 0), Err(Refusal::Exhausted));
    assert_eq!(c.pulse(2, 0, 0), Err(Refusal::ForeignGeneration));
    assert_eq!(c.reset(1), Err(Refusal::SameGeneration));
    assert_eq!(c.snapshot(), end);
    c.reset(2).unwrap();
    assert_eq!(c.snapshot().last_admission(), None);
    assert_eq!(c.snapshot().serial(), None);
}

#[test]
fn delivery_floor_uses_serial_distance_even_on_expiry() {
    for (span, elapsed, short) in [(255, 318_749_999, true), (255, 318_750_000, false), (256, 318_750_000, false)] {
        let mut c = start();
        c.pulse(1, 1, 0).unwrap();
        c.pulse(1, 2, 2_500_000).unwrap();
        c.pulse(1, 2 + span, 2_500_000 + elapsed).unwrap();
        let v = c.snapshot();
        assert!(v.events().prior_expiry && v.events().known_gap);
        assert_eq!(v.events().short, short);
        assert_eq!(v.quarantine_count(), short.then_some(0));
    }
}

#[test]
fn slow_master_recovers_on_pair() {
    let mut c = start();
    for (i, t) in [0, 2_500_000, 502_500_000].into_iter().enumerate() {
        c.pulse(1, i as u64, t).unwrap()
    }
    assert!(c.snapshot().lost(502_500_000));
    c.pulse(1, 3, 1_002_500_000).unwrap();
    assert!(c.snapshot().events().prior_expiry);
    assert_eq!(c.snapshot().bpm(1_002_500_000), Some(5.0));
    c.unknown_loss(1).unwrap();
    assert_eq!(c.snapshot().points(), 0);
    assert!(c.snapshot().lost(13_002_500_001));
}

#[test]
fn quarantine_needs_one_unbroken_beat() {
    let mut c = start();
    for i in 0..25 {
        c.pulse(1, i, 0).unwrap()
    }
    assert!(c.snapshot().events().tied);
    for i in 1..=48 {
        c.pulse(1, 24 + i + u64::from(i >= 24), i * 20_000_000).unwrap();
        assert_eq!(c.snapshot().period(i * 20_000_000).is_some(), i == 48);
    }
}

#[test]
fn span_gate_precedes_count_eviction() {
    for first in [249, 250] {
        let trigger = Trigger { residual_ns: 3_000_000, fraction: 16384, growth: 16384, consistency: 16384 };
        let mut c = Estimator::new(1, Settings::new(6, 1_250_000, Some(trigger)).unwrap());
        let hit = first + 6;
        for i in core::iter::once(0).chain(first..hit) {
            c.pulse(1, i, i * 20_000_000).unwrap();
        }
        for i in hit..=hit + 2 {
            c.pulse(1, i, (hit - 1 + i) * 10_000_000).unwrap();
            let s = c.snapshot();
            assert_eq!(s.pending_step(), i == 255 || i == 257);
            assert!(!s.events().span_eviction);
            assert_eq!(s.events().span_cancelled, first == 249 && i == 256);
            assert_eq!(s.words()[11] >> 48, u64::from(first == 249 && i == 256));
            assert_eq!(Snapshot::from_words(s.words()), Some(s));
            if first == 249 && i == 256 {
                let fit = s.diagnostic_fit().unwrap();
                assert_eq!((s.points(), fit.p, fit.q), (7, 4_340_000_000, 244));
            }
            if i == 258 {
                assert!(s.events().truncated);
                assert_eq!(s.points(), 3);
            }
        }
    }
}

fn step_pair(growth: u32, consistency: u32, a: u64, b: u64) -> Snapshot {
    let trigger = Trigger { residual_ns: 3_000_000, fraction: 0, growth, consistency };
    let mut c = Estimator::new(1, Settings::new(12, 1_250_000, Some(trigger)).unwrap());
    for i in 0..4 {
        c.pulse(1, i, i * 20_000_000).unwrap();
    }
    c.pulse(1, 4, 60_000_000 + a).unwrap();
    assert!(c.snapshot().pending_step());
    c.pulse(1, 5, 60_000_000 + a + b).unwrap();
    c.snapshot()
}

#[test]
fn strict_growth_inclusive_consistency() {
    for delta in [-1_i64, 0, 1] {
        let s = step_pair(32_768, 65_536, 24_000_000, (21_500_000 + delta) as u64);
        assert_eq!(s.events().truncated, delta > 0);
        let s = step_pair(0, 16_384, 40_000_000, (50_000_000 + delta) as u64);
        assert_eq!(s.events().truncated, delta <= 0);
        assert_eq!(s.events().inconsistent, delta > 0);
        assert_eq!(s.quarantine_count(), (delta > 0).then_some(0));
    }
}

#[test]
fn rollback_watermark_and_failed_interval() {
    let mut c = start();
    for (i, ns) in [0, 20_000_000, 10_000_000, 15_000_000].into_iter().enumerate() {
        c.pulse(1, i as u64, ns).unwrap();
    }
    assert_eq!(c.snapshot().rollback_count(), 2);
    assert_eq!(c.snapshot().last_arrival(), Some(20_000_000));
    c.pulse(1, 4, 21_000_000).unwrap();
    assert!(c.snapshot().events().short);
    assert_eq!(c.snapshot().points(), 1);
    assert_eq!(c.snapshot().diagnostic_fit(), None);
    assert_eq!(c.snapshot().period(21_000_000), None);
}

// Sum pairwise slopes weighted by squared serial distance. This checks
// both unreduced terms without using the estimator's moment formula.
fn check_fit(s: Snapshot, now: u64, points: &[(u64, u64)]) {
    let (mut p, mut q) = (0u128, 0u64);
    for (k, &(i, t)) in points.iter().enumerate() {
        for &(j, u) in &points[k + 1..] {
            p += u128::from(j - i) * u128::from(u - t);
            q += (j - i).pow(2);
        }
    }
    let actual = s.period(now).unwrap();
    assert_eq!((actual.p, actual.q), (p, q));
}

#[test]
fn cancelled_step_bridges_a_delivered_pulse_until_the_anchor_ages_out() {
    let trigger = Trigger { residual_ns: 3_000_000, fraction: 16_384, growth: 16_384, consistency: 16_384 };
    for width in 4..=24 {
        let mut c = Estimator::new(1, Settings::new(width, 1_250_000, Some(trigger)).unwrap());
        let time = |i: u64| i * 20_000_000;
        for i in [0, 251, 252, 253, 254] {
            c.pulse(1, i, time(i)).unwrap();
        }
        c.pulse(1, 255, time(255) + 15_000_000).unwrap();
        assert!(c.snapshot().pending_step());
        for i in 256..=256 + u64::from(width) {
            c.pulse(1, i, time(i)).unwrap();
            let s = Snapshot::from_words(c.snapshot().words()).unwrap();
            assert_eq!(s.events().span_cancelled, i == 256);
            // At width four, count eviction already removed serial zero.
            assert_eq!(s.events().span_eviction, i == 256 && width > 4);
            assert!(!s.events().known_gap);
            assert_eq!(s.rollback_count(), 0);
            // 0 aged out. 255 was delivered but never joined the fit.
            let all: Vec<_> = (251..=254).chain(256..=i).map(|j| (j, time(j))).collect();
            let points = &all[all.len().saturating_sub(usize::from(width) + 1)..];
            check_fit(s, time(i), points);
            let intervals = (points.len() - 1) as u8;
            let bridged = i < 256 + u64::from(width);
            assert_eq!(s.current_support(time(i)), Some(Support { intervals, window: width, bridged }));
        }
    }
}

#[test]
fn larger_opposite_residual_is_not_a_step() {
    for (first, second) in [(70, 115), (86, 91)] {
        let samples = [0, 20, 40, 60, first, second].map(|ms| ms * 1_000_000u64);
        let points = samples.into_iter().enumerate().map(|(i, t)| (i as u64, t)).collect::<Vec<_>>();
        for trigger in [false, true] {
            let mut c = if trigger { start() } else { Estimator::new(1, Settings::new(12, 1_250_000, None).unwrap()) };
            for &(i, t) in &points {
                c.pulse(1, i, t).unwrap();
                assert_eq!(c.snapshot().pending_step(), trigger && i == 4);
            }
            let s = c.snapshot();
            assert!(!s.events().inconsistent && !s.events().truncated);
            assert_eq!(s.current_support(samples[5]), Some(Support { intervals: 5, window: 12, bridged: false }));
            check_fit(s, samples[5], &points);
        }
    }
}

#[test]
fn rollback_disarms_pending_step_before_another_clock_arrives() {
    let mut c = start();
    for (i, ms) in [0, 20, 40, 60, 70].into_iter().enumerate() {
        c.pulse(1, i as u64, ms * 1_000_000).unwrap();
    }
    assert!(c.snapshot().pending_step());
    c.pulse(1, 5, 69_999_999).unwrap();
    let s = c.snapshot();
    assert!(s.events().rollback);
    assert!(!s.pending_step());
    assert_eq!(s.last_arrival(), Some(70_000_000));
    assert_eq!(s.retained_intervals(), 3);
}

#[test]
fn step_or_single_outlier() {
    for (t, truncated) in [(80_000_000, true), (100_000_000, false)] {
        let mut c = start();
        for (i, ns) in [0, 20_000_000, 40_000_000, 60_000_000, 70_000_000].into_iter().enumerate() {
            c.pulse(1, i as u64, ns).unwrap();
        }
        assert!(c.snapshot().pending_step());
        let pending = c.snapshot();
        assert_eq!(pending.retained_intervals(), 3);
        assert_eq!((pending.words()[11] >> 5) & 31, 3);
        assert_eq!(pending.current_support(70_000_000), None);
        assert_eq!(c.snapshot().period(70_000_000), None);
        c.pulse(1, 5, t).unwrap();
        let samples = [(0, 0), (1, 20_000_000), (2, 40_000_000), (3, 60_000_000), (4, 70_000_000), (5, t)];
        check_fit(c.snapshot(), t, if truncated { &samples[3..] } else { &samples });
        assert_eq!(c.snapshot().events().truncated, truncated);
        assert_eq!(c.snapshot().points(), if truncated { 3 } else { 6 });
        assert_eq!(c.snapshot().window_intervals(), 12);
        assert_eq!(c.snapshot().retained_intervals(), if truncated { 2 } else { 5 });
        assert_eq!(c.snapshot().current_support(t).unwrap().intervals, if truncated { 2 } else { 5 });
    }
}

#[test]
fn support_measures_observations_even_when_spacing_is_irregular() {
    let mut c = Estimator::new(1, Settings::new(12, 1_250_000, None).unwrap());
    assert_eq!(c.snapshot().current_support(0), None);
    for i in 0..=11 {
        c.pulse(1, i, i * 14_000_000).unwrap();
    }
    let now = 11 * 14_000_000 + 101_000_000;
    c.pulse(1, 12, now).unwrap();
    assert_eq!(c.snapshot().current_support(now), Some(Support { intervals: 12, window: 12, bridged: false }));
    c.unknown_loss(1).unwrap();
    assert_eq!(c.snapshot().current_support(now), None);
}

#[test]
fn full_window_survives_transfer_and_ages_out_a_serial_gap() {
    assert_eq!(Snapshot::default().window_intervals(), 0);
    assert_eq!(Snapshot::default().current_support(0), None);
    for width in 2..=24 {
        let mut c = Estimator::new(1, Settings::new(width, 1_250_000, None).unwrap());
        let gap = width + 2;
        for i in 0..=gap + width {
            let serial = u64::from(i) + u64::from(i >= gap);
            let now = serial * 20_000_000;
            c.pulse(1, serial, now).unwrap();
            let s = Snapshot::from_words(c.snapshot().words()).unwrap();
            assert_eq!(s.window_intervals(), width);
            assert_eq!(s.retained_intervals(), i.min(width));
            assert_eq!(s.period(now).is_some(), i > 0);
            assert_eq!(s.retained_intervals() == s.window_intervals(), i >= width);
            let bridged = (gap..gap + width).contains(&i);
            assert_eq!(s.serial_span(), i.min(width) + u8::from(bridged));
            let expected = (i > 0).then_some(Support { intervals: i.min(width), window: width, bridged });
            assert_eq!(s.current_support(now), expected);
            if i == width {
                assert_eq!(s.current_support(now + 480_000_000), expected);
                assert_eq!(s.current_support(now + 480_000_001), None);
                assert_eq!(s.retained_intervals(), width);
            }
        }
    }
}
