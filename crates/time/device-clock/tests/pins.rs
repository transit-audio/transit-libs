//! Original synthetic streams. Integer oracles use elapsed time from known
//! physical rates, without evaluating the estimator's regression equations.
use transit_time_device_clock::{Direction, Estimator, Key, Observation, Quality, ReadError, Update};

const HOST: u64 = (1 << 60) + 37;
const FIRST: u64 = (1 << 55) + 7;
const NOW: u64 = HOST + 100_000_000;
const KEY: Key = Key { generation: 5, domain: 2, direction: Direction::Output };

fn point(i: u32) -> Observation {
    let ns = i64::from(i) * 50_000_000;
    let backend = -(1_i64 << 56) + ns;
    Observation {
        key: KEY,
        first_frame: FIRST + u64::from(i) * 6_400,
        frames: 6_400,
        nominal_hz: 128_000,
        host_ns: HOST + ns as u64,
        backend_callback_ns: backend,
        backend_frame_ns: backend,
        quality: Quality::Measured,
        source_uncertainty_ns: Some(0),
        discontinuity: false,
    }
}

fn prepared() -> Estimator {
    let mut fit = Estimator::new(KEY);
    assert_eq!(fit.update(point(0)), Update::Warmup);
    assert_eq!(fit.update(point(1)), Update::Warmup);
    assert_eq!(fit.update(point(2)), Update::Fitted);
    fit
}

#[test]
fn coarse_backend_ticks_are_observations_but_cannot_establish_a_slope_alone() {
    use transit_time_device_clock::FitError;
    let mut fit = Estimator::new(KEY);
    for i in 0..3 {
        let p = Observation { backend_callback_ns: point(0).backend_callback_ns, ..point(i) };
        assert_eq!(fit.update(p), if i < 2 { Update::Warmup } else { Update::Rejected(FitError::ZeroSpread) });
    }
    assert_eq!(fit.counts().discontinuities, 0);
    assert_eq!(fit.counts().rejected, 1);
    assert_eq!(fit.len(), 3);
}

#[test]
fn missing_bound_is_distinct_from_measured_zero() {
    let mut fit = Estimator::new(KEY);
    fit.update(point(0));
    fit.update(Observation { source_uncertainty_ns: None, ..point(1) });
    fit.update(point(2));
    let info = fit.snapshot().unwrap().info();
    assert_eq!(info.source_uncertainty_ns, None);
    assert_eq!(info.quality, Quality::Measured);
    assert_eq!(info.residual_ns.to_bits(), 0);
    assert_eq!(prepared().snapshot().unwrap().info().source_uncertainty_ns, Some(0));
}

#[test]
fn rational_oracle_on_both_sides_of_large_origins() {
    for (direction, shift) in [(Direction::Input, -15_625_i64), (Direction::Output, 15_625)] {
        let key = Key { direction, ..KEY };
        let mut fit = Estimator::new(key);
        for i in 0..=2 {
            let mut p = point(i);
            p.key = key;
            p.backend_frame_ns += shift;
            fit.update(p);
        }
        let map = fit.snapshot().unwrap();
        let info = map.info();
        assert_eq!(info.period_ns.to_bits(), 7_812.5_f64.to_bits());
        assert_eq!(info.residual_ns.to_bits(), 0);
        assert_eq!(info.fs_per_frame, 7_812_500_000);
        assert_eq!(info.source_uncertainty_ns, Some(0));
        assert_eq!(info.last_frame, FIRST + 32_000);
        for j in 0..=32_000_u64 {
            let twice = (j as i64) * 15_625 + 2 * shift;
            let elapsed = (twice + twice.signum()) / 2;
            let host = HOST.checked_add_signed(elapsed).unwrap();
            let read = map.frame_to_host(key, FIRST + j, NOW).unwrap();
            assert_eq!(read.value, host, "frame {j}, shift {shift}");
            assert_eq!(map.host_to_frame(key, host, NOW).unwrap().value, FIRST + j);
        }
    }
}

#[test]
fn inverse_checks_coverage_after_rounding_local_delta() {
    let mut fit = Estimator::new(KEY);
    for i in 0..=2 {
        let mut p = point(i);
        p.nominal_hz = 125_000;
        p.first_frame = FIRST + u64::from(i) * 6_250;
        p.frames = 6_250;
        fit.update(p);
    }
    let map = fit.snapshot().unwrap();
    let at = |delta| map.host_to_frame(KEY, HOST.checked_add_signed(delta).unwrap(), NOW).map(|r| r.value);
    assert_eq!(at(-4_000), Err(ReadError::OutsideCoverage));
    assert_eq!(at(-3_999), Ok(FIRST));
    assert_eq!(at(3_999), Ok(FIRST));
    assert_eq!(at(4_000), Ok(FIRST + 1));
    assert_eq!(at(1 << 40), Err(ReadError::OutsideCoverage));
    assert_eq!(at((1 << 40) + 1), Err(ReadError::Arithmetic));
    assert_eq!(at(-(1 << 40) - 1), Err(ReadError::Arithmetic));
}

#[test]
fn read_precedence_and_snapshot_lifetime() {
    let mut fit = prepared();
    let map = fit.snapshot().unwrap();
    let foreign = Key { generation: 6, ..KEY };
    let read = |key, f, now| map.frame_to_host(key, f, now).map(|r| r.value);
    assert_eq!(read(foreign, 0, 0), Err(ReadError::WrongClock));
    assert_eq!(read(KEY, 0, NOW - 1), Err(ReadError::Stale));
    assert_eq!(read(KEY, FIRST - 1, NOW), Err(ReadError::OutsideCoverage));
    assert_eq!(read(KEY, FIRST + 32_001, NOW), Err(ReadError::OutsideCoverage));
    assert_eq!(read(KEY, FIRST, NOW + 100_000_000), Ok(HOST));
    assert_eq!(read(KEY, FIRST, NOW + 100_000_001), Err(ReadError::Stale));
    assert_eq!(fit.update(Observation { key: foreign, ..point(3) }), Update::Foreign);
    assert_eq!(fit.update(point(2)), Update::Reordered);
    assert_eq!(fit.snapshot().unwrap().info().revision, 1);
    assert_eq!(fit.update(point(3)), Update::Fitted);
    assert_eq!(fit.snapshot().unwrap().info().revision, 2);
    for (flag, outcome) in [(false, Update::Invalid), (true, Update::AcquisitionBreak)] {
        let bad = Observation { quality: Quality::Invalid, discontinuity: flag, ..point(4) };
        assert_eq!(fit.update(bad), outcome);
        assert!(fit.snapshot().is_err());
    }
    assert_eq!(fit.counts().invalidations(), 2);
    assert_eq!(map.info().revision, 1);
    assert_eq!(read(KEY, FIRST, NOW), Ok(HOST));
}

#[test]
fn frame_backstep_despite_advancing_callback() {
    for (quality, backstep, breaks) in
        [(Quality::BackendEstimate, 2_000_000, false), (Quality::BackendEstimate, 2_000_001, true), (Quality::Measured, 1, true)]
    {
        let mut fit = Estimator::new(KEY);
        let mut initial = point(0);
        initial.quality = quality;
        initial.backend_frame_ns += 55_000_000;
        fit.update(initial);
        let mut next = point(1);
        next.quality = quality;
        next.backend_frame_ns = initial.backend_frame_ns - backstep;
        assert_eq!(fit.update(next), if breaks { Update::Discontinuity } else { Update::Warmup });
        assert_eq!(fit.counts().discontinuities, u64::from(breaks));
    }
}

#[test]
fn separate_rates_and_quality_evidence() {
    // Exactly 50,005,000 host ns per 6,400 frames (+100 ppm period).
    // The common backend's origin and epoch disappear from the result.
    for quality in [Quality::Measured, Quality::BackendEstimate, Quality::Arrival] {
        let mut fit = Estimator::new(KEY);
        for i in 0..=4 {
            let mut p = point(i);
            p.host_ns += u64::from(i) * 5_000;
            p.source_uncertainty_ns = Some(u64::from(i + 1));
            if i == 1 {
                p.quality = quality;
            }
            fit.update(p);
        }
        let map = fit.snapshot().unwrap();
        let now = HOST + 200_020_000;
        let info = map.info();
        assert_eq!(info.quality, quality);
        assert_eq!(info.source_uncertainty_ns, (quality == Quality::Measured).then_some(5));
        assert_eq!(info.period_ns, 7_813.281_25);
        assert_eq!(info.fs_per_frame, 7_813_281_250);
        assert_eq!(info.span_ns, 200_020_000);
        let read = map.frame_to_host(KEY, FIRST + 32_000, now + 11).unwrap();
        assert_eq!(read.value, HOST + 250_025_000);
        assert_eq!(read.age_ns, 11);
        assert_eq!(read.conversion_uncertainty, None);
        assert!(read.projected);
    }
}

#[test]
fn step_reacquires_before_it_can_publish() {
    // A 12 ms shift after 64 callbacks. Once all four newest points
    // agree, their 30 ms span is enough for recovery but not publication.
    let mut fit = Estimator::new(KEY);
    let mut updates = Vec::new();
    for i in 0..=74 {
        let elapsed = i * 10_000_000;
        let mut p = point(0);
        p.first_frame += 1_280 * i;
        p.frames = 1_280;
        p.host_ns += elapsed + if i >= 64 { 12_000_000 } else { 0 };
        p.backend_callback_ns += elapsed as i64;
        p.backend_frame_ns += elapsed as i64;
        let update = fit.update(p);
        if i >= 64 {
            updates.push(update);
        }
        if i == 63 {
            assert_eq!(fit.len(), 64);
        }
        if i == 67 {
            assert_eq!(fit.len(), 4);
            assert!(fit.snapshot().is_err());
        }
    }
    assert!(updates[..3].iter().all(|u| matches!(u, Update::Rejected(_))));
    assert_eq!(&updates[3..10], &[Update::Warmup; 7]);
    assert_eq!(updates[10], Update::Fitted);
    assert_eq!(fit.counts().rejected, 3);
    assert_eq!(fit.counts().discontinuities, 1);
    assert_eq!(fit.snapshot().unwrap().info().revision, 55);
}

#[test]
fn arithmetic_offset_is_not_warmup_even_when_the_tail_spans_only_60_ms() {
    use transit_time_device_clock::FitError;
    for (direction, sign) in [(Direction::Input, -1_i64), (Direction::Output, 1)] {
        let key = Key { direction, ..KEY };
        for magnitude in [1_i64 << 40, (1_i64 << 40) + 1] {
            let mut fit = Estimator::new(key);
            for i in 0..=8_u32 {
                let ns = i64::from(i) * 20_000_000;
                let p = Observation {
                    key,
                    first_frame: FIRST + u64::from(i) * 2_560,
                    frames: 2_560,
                    host_ns: HOST + ns as u64,
                    backend_callback_ns: ns,
                    backend_frame_ns: ns + sign * magnitude,
                    ..point(0)
                };
                let result = fit.update(p);
                if i < 5 {
                    assert_eq!(result, Update::Warmup);
                    assert_eq!(fit.snapshot(), Err(ReadError::Warmup));
                } else if magnitude == 1 << 40 {
                    assert_eq!(result, Update::Fitted);
                    let map = fit.snapshot().unwrap();
                    assert_eq!(map.frame_to_host(key, FIRST, p.host_ns).unwrap().value, HOST.checked_add_signed(sign * magnitude).unwrap());
                } else {
                    assert_eq!(result, Update::Rejected(FitError::Arithmetic));
                    assert_eq!(fit.snapshot(), Err(ReadError::Absent));
                    assert_eq!(fit.counts().rejected, u64::from(i - 4));
                }
                assert_eq!(fit.len(), i as usize + 1);
                assert_eq!(fit.counts().invalidations(), 0);
            }
        }
    }
}

#[test]
fn arithmetic_span_withdraws_a_map_until_normal_eviction() {
    use transit_time_device_clock::FitError;
    // At 10 kHz, frame floor(2^40 / 100_000) + 1 first exceeds the local
    // time bound. A large initial ordinal gap puts that frame at point 4.
    // Its four-point tail already spans 150 ms and would fit immediately
    // if an arithmetic error incorrectly triggered step recovery.
    let limit_frames = (1_u64 << 40) / 100_000;
    let mut fit = Estimator::new(KEY);
    let mut pinned = None;
    for i in 0..=64_u64 {
        let frame = if i == 0 { 0 } else { limit_frames + 1 - 1_500 + (i - 1) * 500 };
        let ns = frame * 100_000;
        let result = fit.update(Observation {
            nominal_hz: 10_000,
            first_frame: FIRST + frame,
            frames: 500,
            host_ns: HOST + ns,
            backend_callback_ns: ns as i64,
            backend_frame_ns: ns as i64,
            ..point(0)
        });
        match i {
            0 | 1 => assert_eq!(result, Update::Warmup),
            2 | 3 | 64 => {
                assert_eq!(result, Update::Fitted);
                if i == 3 {
                    pinned = Some(fit.snapshot().unwrap());
                }
                let info = fit.snapshot().unwrap().info();
                assert_eq!(info.revision, if i == 64 { 3 } else { i - 1 });
                assert_eq!(info.first_frame, if i == 64 { FIRST + limit_frames + 1 - 1_500 } else { FIRST });
            }
            _ => {
                assert_eq!(result, Update::Rejected(FitError::Arithmetic), "point {i}");
                assert_eq!(fit.snapshot(), Err(ReadError::Absent));
                assert_eq!(fit.counts().fitted, 2);
                let old = pinned.unwrap();
                let frame = old.info().observed_frame;
                let reading = old.frame_to_host(KEY, frame, HOST + ns);
                if i <= 5 {
                    // The second rejection is exactly at the old deadline.
                    assert_eq!(reading.unwrap().info.revision, 2);
                    if i == 5 {
                        assert_eq!(old.frame_to_host(KEY, frame, HOST + ns + 1), Err(ReadError::Stale));
                    }
                } else {
                    assert_eq!(reading, Err(ReadError::Stale));
                }
            }
        }
        assert_eq!(fit.len(), (i as usize + 1).min(64));
        assert_eq!(fit.counts().discontinuities, 0);
    }
    assert_eq!(fit.counts().rejected, 60);
}

#[test]
fn arithmetic_recovery_counts_window_advances_after_the_last_bad_stamp() {
    use transit_time_device_clock::FitError;
    // Keep the frame clock affine. The backend callback catches up to
    // it after a single oversized delay or a whole window of them.
    let delay = (1_i64 << 40) + 1;
    for bad in [1_u64, 80] {
        for (first_ms, interval_ms, restored) in [(4_u64, 4_u64, 64_u64), (1, 4, 65), (1, 1, 253)] {
            let mut fit = Estimator::new(KEY);
            for n in 1..=bad + restored {
                let ms = if n <= bad { 4 * (n - 1) } else { 4 * (bad - 1) + first_ms + interval_ms * (n - bad - 1) };
                let ns = ms * 1_000_000;
                let result = fit.update(Observation {
                    first_frame: FIRST + ms * 128,
                    frames: 128,
                    host_ns: HOST + ns,
                    backend_frame_ns: ns as i64 + delay,
                    backend_callback_ns: ns as i64 + if n <= bad { 0 } else { delay },
                    ..point(0)
                });
                if n == bad + restored {
                    assert_eq!(result, Update::Fitted);
                    assert_eq!(fit.snapshot().unwrap().info().revision, 1);
                    assert_eq!(fit.len(), 64);
                } else if ms < 100 {
                    assert_eq!(result, Update::Warmup);
                } else {
                    assert_eq!(result, Update::Rejected(FitError::Arithmetic));
                    assert_eq!(fit.snapshot(), Err(ReadError::Absent));
                }
                assert_eq!(fit.counts().discontinuities, 0);
            }
        }
    }
}

#[test]
fn a_later_residual_step_can_extend_warmup_past_eviction() {
    // Once the oversized delays age out, the last 3 ms outlier becomes
    // visible to the model. The four-point step starts a new span.
    let mut fit = Estimator::new(KEY);
    let delay = (1_i64 << 40) + 1;
    for n in 0..=111_u64 {
        let ns = (n * 4_000_000) as i64;
        let update = fit.update(Observation {
            first_frame: FIRST + n * 512,
            frames: 512,
            host_ns: HOST + ns as u64,
            backend_frame_ns: ns + delay + if n == 26 { 3_000_000 } else { 0 },
            backend_callback_ns: ns + if n < 26 { 0 } else { delay },
            ..point(0)
        });
        match n {
            0..=24 => assert_eq!(update, Update::Warmup),
            25..=88 => assert_eq!(update, Update::Rejected(transit_time_device_clock::FitError::Arithmetic)),
            89..=110 => {
                assert_eq!(update, Update::Warmup);
                assert_eq!(fit.counts().discontinuities, 1);
                assert_eq!(fit.snapshot(), Err(ReadError::Warmup));
            }
            _ => {
                assert_eq!(update, Update::Fitted);
                assert_eq!(fit.snapshot().unwrap().info().span_ns, 100_000_000);
            }
        }
    }
}

#[test]
fn arithmetic_deadline_failure_does_not_count_a_restart() {
    use transit_time_device_clock::FitError;
    // The previous map ends exactly at u64::MAX. A retry on the last
    // four points would fail identically but change history and counters.
    let mut fit = Estimator::new(KEY);
    for i in 0..=4 {
        let mut p = point(i);
        p.host_ns = u64::MAX - 250_000_000 + (p.host_ns - HOST);
        let update = fit.update(p);
        if i == 3 {
            assert_eq!(fit.snapshot().unwrap().info().valid_until_ns, u64::MAX);
        }
        if i == 4 {
            assert_eq!(update, Update::Rejected(FitError::Arithmetic));
            assert_eq!(fit.snapshot(), Err(ReadError::Absent));
        }
    }
    assert_eq!(fit.counts().discontinuities, 0);
    assert_eq!(fit.counts().rejected, 1);
    assert_eq!(fit.len(), 5);
}

#[test]
fn projection_overflow_and_bad_observations_fail_closed() {
    use transit_time_device_clock::FitError;
    for host_overflow in [false, true] {
        let mut fit = Estimator::new(KEY);
        for i in 0..=2 {
            let mut p = point(i);
            if host_overflow {
                p.host_ns = u64::MAX - 100_000_000 + (p.host_ns - HOST);
            } else {
                p.first_frame = u64::MAX - 19_200 + (p.first_frame - FIRST);
            }
            let result = fit.update(p);
            if i == 2 {
                assert_eq!(result, Update::Rejected(FitError::Arithmetic));
            }
        }
        assert!(fit.snapshot().is_err());
    }
    for bad in [
        Observation { nominal_hz: 7_999, ..point(3) },
        Observation { nominal_hz: 768_001, ..point(3) },
        Observation { first_frame: u64::MAX, ..point(3) },
        Observation { frames: 0, ..point(3) },
        Observation { backend_frame_ns: i64::MIN, ..point(3) },
    ] {
        let mut fit = prepared();
        assert_eq!(fit.update(bad), Update::Invalid);
        assert!(fit.is_empty());
        assert!(fit.snapshot().is_err());
    }
}
