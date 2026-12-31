use transit_time_musical::{Change, Error, Frame, Limit::Unlimited, Limits, PreparedMap, Stop, Tempo, Tick};
const G: i128 = 1 << 70;
fn map(hz: u32, tempo: Tempo) -> PreparedMap {
    PreparedMap::prepare(hz, &[Change { tick: Tick(0), tempo }], Limits { bytes: Unlimited, visits: Unlimited }, Stop::Never).result.unwrap()
}

#[test]
fn exact_join_selects_new_row() {
    let changes = [Change { tick: Tick(0), tempo: Tempo::Micros(500_000) }, Change { tick: Tick(1), tempo: Tempo::Micros(250_000) }];
    let m = PreparedMap::prepare(48_000, &changes, Limits { bytes: Unlimited, visits: Unlimited }, Stop::Never).result.unwrap();
    assert_eq!(m.active_change(Frame(25)), Ok(1));
    assert_eq!(m.sample_threshold(Frame(25)).unwrap().code, G);
}

#[test]
fn complementary_remainders_restore_exact_boundary() {
    // At 48 kHz each tick spans us / 20_000 frames. Neither of the
    // first two durations terminates in binary. Their floors at 96
    // fractional grid bits sum to one unit below the exact join.
    // The preparation interval straddles it and must recover equality.
    let changes = [500_001, 499_999, 250_000].map(Tempo::Micros);
    let changes: [_; 3] = core::array::from_fn(|i| Change { tick: Tick(i as i64), tempo: changes[i] });
    let m = PreparedMap::prepare(48_000, &changes, Limits { bytes: Unlimited, visits: Unlimited }, Stop::Never).result.unwrap();
    for (frame, row) in [(25, 0), (26, 1), (49, 1), (50, 2), (51, 2)] {
        assert_eq!(m.active_change(Frame(frame)), Ok(row));
    }
    let join = m.sample_threshold(Frame(50)).unwrap();
    assert!(join.exact);
    assert_eq!(join.code, 2 * G);
    assert_eq!(m.frame_at_code(G).unwrap().at_or_after, Frame(26));
    for (delta, lo, hi) in [(-1, 49, 50), (0, 50, 50), (1, 50, 51)] {
        let value = m.frame_at_code(join.code + delta).unwrap();
        assert_eq!((value.at_or_before, value.at_or_after), (Frame(lo), Frame(hi)));
    }
    assert_eq!(m.frame_at_code(join.code + G / 2).unwrap().nearest, Frame(56));
}

#[test]
fn adjacent_codes_survive_view_rounding() {
    let m = map(48000, Tempo::Micros(500_000));
    assert_eq!(m.frame_at_code(G + 1).unwrap().at_or_after, Frame(26));
    assert_eq!(m.frame_at_code(-G + 1).unwrap().at_or_after, Frame(-24));
    for s in [-10_000_001, -25, -1, 0, 1, 25, 10_000_001] {
        let c = m.sample_threshold(Frame(s)).unwrap();
        assert_eq!(c.sample, Frame(s));
        assert_eq!(c.code, -(-i128::from(s) * G).div_euclid(25));
        assert_eq!(c.exact, s % 25 == 0);
        for d in -1..=1 {
            assert_eq!(m.frame_at_code(c.code + d).unwrap().at_or_before >= c.sample, d >= 0);
        }
    }
    for sign in [-1, 1] {
        assert_eq!(m.frame_at_code(sign * G / 2).unwrap().nearest, Frame(sign as i64 * 13));
    }
}

#[test]
fn reject_before_projection() {
    let m = map(8000, Tempo::Binary64(1000.0));
    for sign in [-1i64, 1] {
        let end = sign * (1 << 40);
        let c = m.sample_threshold(Frame(end)).unwrap();
        assert!(c.exact);
        assert_eq!(c.code, i128::from(end) * 2 * G);
        assert_eq!(m.frame_at_code(c.code).unwrap().nearest, Frame(end));
        assert_eq!(m.frame_at_code(c.code + i128::from(sign)), Err(Error::Range));
        assert_eq!(m.sample_threshold(Frame(end + sign)), Err(Error::Range));
        let m = map(16000, Tempo::Hundredths(100_000));
        assert_eq!(m.frame_at_code(i128::from(end) * G + i128::from(sign)), Err(Error::Range));
    }
    for x in [i128::MIN, i128::MAX] {
        assert_eq!(m.frame_at_code(x), Err(Error::Range))
    }
    for x in [i64::MIN, i64::MAX] {
        assert_eq!(m.sample_threshold(Frame(x)), Err(Error::Range))
    }
}
