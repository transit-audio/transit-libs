use transit_time_musical::{
    Limit::{AtMost, Unlimited},
    Limits, Stop,
};
const UNLIMITED: Limits = Limits { bytes: Unlimited, visits: Unlimited };
use transit_time_musical::{
    Change, Error, Frame, PreparedMap, Projection,
    Tempo::{self, *},
    Tick,
};

fn at(t: i64, tempo: Tempo) -> Change {
    Change { tick: Tick(t), tempo }
}
fn fixed(tempo: Tempo) -> PreparedMap {
    PreparedMap::prepare(48_000, &[at(0, tempo)], UNLIMITED, Stop::Never).result.unwrap()
}

#[test]
fn legacy_is_the_stored_value() {
    let due = |b| fixed(b).frame_at(Tick(1201)).unwrap().at_or_after;
    assert_eq!(due(Binary64(120.1)), Frame(30_001));
    assert_eq!(due(Hundredths(12_010)), Frame(30_000));
    let place = |b| fixed(b).frame_at(Tick(7)).unwrap().nearest;
    assert_eq!(place(Binary64(67.2)), Frame(312));
    assert_eq!(place(Hundredths(6720)), Frame(313));
    assert_eq!(fixed(Micros(500_000)).frame_at(Tick(960)).unwrap().nearest, Frame(24_000));
}

#[test]
fn placement_and_eligibility_differ() {
    let map = fixed(Binary64(96.));
    for sign in [-1, 1] {
        let x = map.frame_at(Tick(sign * 130)).unwrap();
        assert_eq!(x.nearest, Frame(sign * 4063));
        assert_eq!(x.at_or_before, Frame(if sign < 0 { -4063 } else { 4062 }));
        assert_eq!(x.at_or_after, Frame(if sign < 0 { -4062 } else { 4063 }));
        assert_eq!(fixed(Binary64(150.)).tick_at(Frame(sign * 10)).unwrap().nearest, Tick(sign));
    }
}

#[test]
fn split_and_pedal_inputs() {
    for (tempo, tick, f) in [(159., 53, 1000), (90., 3840, 128_000)] {
        let map = PreparedMap::prepare(48_000, &[at(0, Binary64(tempo)), at(tick, Binary64(120.))], UNLIMITED, Stop::Never).result.unwrap();
        assert_eq!(map.frame_at(Tick(tick)).unwrap().at_or_after, Frame(f));
        assert_eq!(map.tick_at(Frame(f)).unwrap().at_or_before, Tick(tick));
        assert_eq!(map.active_change(Frame(f - 1)), Ok(0));
        assert_eq!(map.active_change(Frame(f)), Ok(1));
    }
    for (b, end, t) in [(114., 500, 19), (114., 501, 20), (120., 500, 20)] {
        assert_eq!(fixed(Binary64(b)).tick_at(Frame(end)).unwrap().at_or_after, Tick(t));
    }
}

#[test]
fn segment_splits_preserve_absolute_phase() {
    let map = fixed(Binary64(120.1));
    let split =
        PreparedMap::prepare(48_000, &(0..=10_000).map(|i| at(i, Binary64(120.1))).collect::<Vec<_>>(), UNLIMITED, Stop::Never).result.unwrap();
    for t in -500..=10_010 {
        let x = map.frame_at(Tick(t)).unwrap();
        assert_eq!(split.frame_at(Tick(t)), Ok(x));
        assert_eq!(split.tick_at(x.nearest).unwrap().nearest, Tick(t));
        assert_eq!(split.tick_at(x.at_or_after).unwrap().at_or_before, Tick(t));
    }
}

#[test]
fn coincident_changes_and_frame_round_trip() {
    let map =
        PreparedMap::prepare(8000, &[at(0, Binary64(1000.)), at(1, Binary64(1000.)), at(2, Binary64(800.))], UNLIMITED, Stop::Never).result.unwrap();
    assert_eq!(map.active_change(Frame(-1)), Ok(0));
    assert_eq!(map.active_change(Frame(1)), Ok(2));
    for f in -100..=100 {
        let tick = map.tick_at(Frame(f)).unwrap().nearest;
        assert_eq!(map.frame_at(tick).unwrap().nearest, Frame(f));
    }
}

#[test]
fn complementary_durations_resolve_exact_equality() {
    let mut events = vec![];
    let mut t = 0;
    let rates = [61, 67, 71, 73, 79, 83, 89, 97, 101, 103, 107, 109, 113, 127, 131, 137, 139, 149, 151, 157, 163, 167, 173, 179];
    for pass in 0..2 {
        for b in rates {
            events.push(at(t, Binary64(b as f64)));
            t += if pass == 0 { 1 } else { b - 1 };
        }
    }
    events.push(at(t, Micros(500_000)));
    let map = PreparedMap::prepare(48_000, &events, UNLIMITED, Stop::Never).result.unwrap();
    let f = Frame(72_000);
    assert_eq!(map.frame_at(Tick(t)), Ok(Projection { at_or_before: f, at_or_after: f, nearest: f }));
    assert_eq!(map.tick_at(f).unwrap().at_or_after, Tick(t));
}

#[test]
fn rejects_invalid_maps_and_out_of_domain_results() {
    let zero = at(0, Binary64(120.));
    let err = |hz, c: &[Change]| match PreparedMap::prepare(hz, c, UNLIMITED, Stop::Never).result.unwrap_err() {
        transit_time_musical::Failure::Map(e) => e,
        other => panic!("{other:?}"),
    };
    for hz in [7999, 768_001] {
        assert_eq!(err(hz, &[zero]), Error::Rate);
    }
    for b in [
        Binary64(-0.),
        Binary64(f64::NAN),
        Binary64(f64::INFINITY),
        Binary64(4.99),
        Binary64(1000.1),
        Hundredths(499),
        Hundredths(100_001),
        Micros(0),
        Micros(59_999),
        Micros(12_000_001),
    ] {
        assert_eq!(err(48_000, &[at(0, b)]), Error::Tempo);
    }
    assert_eq!(err(8000, &[]), Error::Count);
    assert_eq!(err(8000, &vec![zero; 10_002]), Error::Order);
    assert_eq!(err(8000, &[zero, zero]), Error::Order);
    assert_eq!(err(8000, &[at(1, zero.tempo)]), Error::Order);
    assert_eq!(err(768_000, &[zero, at(1 << 41, zero.tempo)]), Error::Range);
    let map = PreparedMap::prepare(8000, &[at(0, Binary64(1000.))], UNLIMITED, Stop::Never).result.unwrap();
    for sign in [-1, 1] {
        assert_eq!(map.frame_at(Tick(sign << 41)).unwrap().nearest, Frame(sign << 40));
        assert_eq!(map.tick_at(Frame(sign << 40)).unwrap().nearest, Tick(sign << 41));
        assert_eq!(fixed(Binary64(5.)).frame_at(Tick(sign << 41)), Err(Error::Range));
    }
    for x in [i64::MIN, i64::MAX] {
        assert_eq!(map.frame_at(Tick(x)), Err(Error::Range));
        assert_eq!(map.tick_at(Frame(x)), Err(Error::Range));
        assert_eq!(map.active_change(Frame(x)), Err(Error::Range));
    }
}

#[test]
fn fractional_views_and_signed_placement() {
    let m = fixed(Binary64(135.));
    for sign in [-1, 1] {
        let p = m.frame_at_pulse(sign as f64 * 9. / 128.).unwrap();
        assert_eq!(p.nearest(), Frame(sign * 63));
        assert_eq!(p.as_f64(), sign as f64 * 62.5);
        assert_eq!(m.fractional_frame(sign as f64 * 45. / 16.).unwrap().nearest(), p.nearest());
        let inv = m.fractional_tick(p.as_f64()).unwrap();
        assert_eq!(inv.as_pulses(), sign as f64 * 9. / 128.);
        assert_eq!(inv.nearest(), Tick(sign * 3));
    }
    let m = fixed(Binary64(120.));
    let start = m.fractional_frame(1.).unwrap();
    let end = m.fractional_frame(2.5).unwrap();
    assert_eq!(end.difference(start), 37.5);
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX] {
        assert_eq!(m.frame_at_pulse(v).unwrap_err(), Error::Range);
        assert_eq!(m.fractional_tick(v).unwrap_err(), Error::Range);
        assert_eq!(m.fractional_frame(v).unwrap_err(), Error::Range);
    }
}

#[test]
fn live_and_stored_positions_across_edits() {
    use transit_time_musical::{Failure, Retime};
    let a = PreparedMap::prepare(48_000, &[at(0, Binary64(72.)), at(1, Binary64(120.))], UNLIMITED, Stop::Never).result.unwrap();
    let b = PreparedMap::prepare(48_000, &[at(0, Binary64(72.)), at(1, Binary64(48.))], UNLIMITED, Stop::Never).result.unwrap();
    let batch = Retime::prepare(&a, &b, UNLIMITED, Stop::Never).result.unwrap();
    assert_eq!(a.reanchor(&b, Frame(42), 0.).unwrap().as_f64(), 42.5);
    assert_eq!(a.place_in(&b, Frame(42), UNLIMITED, Stop::Never).result, Ok(Frame(43)));
    assert_eq!(batch.place(Frame(42)), Ok(Frame(43)));
    let mut prev = Frame(i64::MIN);
    for x in -200..=4000 {
        let f = batch.place(Frame(x)).unwrap();
        assert!(prev <= f);
        prev = f;
        assert_eq!(a.place_in(&b, Frame(x), UNLIMITED, Stop::Never).result, Ok(f));
    }
    let m = fixed(Binary64(120.));
    let n = fixed(Binary64(144.));
    assert_eq!(m.place_in(&n, Frame(-4875), UNLIMITED, Stop::Never).result, Ok(Frame(-4063)));
    assert_eq!(Retime::prepare(&m, &n, UNLIMITED, Stop::Never).result.unwrap().place(Frame(4875)), Ok(Frame(4063)));
    let other = PreparedMap::prepare(8000, &[at(0, Binary64(1000.))], UNLIMITED, Stop::Never).result.unwrap();
    assert_eq!(m.place_in(&other, Frame(0), UNLIMITED, Stop::Never).result, Err(Failure::RateMismatch));
    assert_eq!(m.reanchor(&other, Frame(0), 0.).unwrap_err(), Failure::RateMismatch);
    assert_eq!(Retime::prepare(&m, &other, UNLIMITED, Stop::Never).result.unwrap_err(), Failure::RateMismatch);
}

#[test]
fn explicit_limits_include_subnormal_direction() {
    use transit_time_musical::{Failure, Retime};
    let m = fixed(Binary64(120.));
    let n = fixed(Binary64(60.));
    let pair = Retime::prepare(&m, &n, UNLIMITED, Stop::Never).result.unwrap();
    let near = PreparedMap::prepare(48_000, &[at(0, Binary64(144.)), at(1, Binary64(120.))], UNLIMITED, Stop::Never).result.unwrap();
    let edge = 1_i64 << 40;
    assert_eq!(near.reanchor(&near, Frame(edge), 0.).unwrap_err(), Failure::UncertainRange);
    assert_eq!(near.place_in(&near, Frame(edge), UNLIMITED, Stop::Never).result, Ok(Frame(edge)));
    for sign in [-1, 1] {
        let x = sign * edge;
        assert_eq!(m.reanchor(&m, Frame(x), 0.).unwrap().as_f64(), x as f64);
        assert_eq!(m.reanchor(&m, Frame(x), sign as f64 * f64::from_bits(1)).unwrap_err(), Failure::Map(Error::Range));
        assert_eq!(m.reanchor(&m, Frame(x), -0.125 * sign as f64).unwrap().as_f64(), x as f64 - 0.125 * sign as f64);
        for v in [1., -1., f64::NAN, f64::INFINITY] {
            assert!(m.reanchor(&m, Frame(0), v).is_err());
        }
        assert_eq!(m.place_in(&n, Frame(x / 2), UNLIMITED, Stop::Never).result, Ok(Frame(x)));
        assert_eq!(pair.place(Frame(x / 2)), Ok(Frame(x)));
        assert_eq!(m.place_in(&n, Frame(x / 2 + sign), UNLIMITED, Stop::Never).result, Err(Failure::Map(Error::Range)));
        assert_eq!(pair.place(Frame(x / 2 + sign)), Err(Error::Range));
        assert_eq!(m.reanchor(&n, Frame(x), 0.).unwrap_err(), Failure::Map(Error::Range));
    }
    for x in [i64::MIN, i64::MAX] {
        assert!(m.reanchor(&m, Frame(x), 0.).is_err());
        assert!(m.place_in(&n, Frame(x), UNLIMITED, Stop::Never).result.is_err());
        assert!(pair.place(Frame(x)).is_err());
    }
}

#[test]
fn reversed_prefixes_cancel_at_exact_half() {
    use transit_time_musical::{Failure, Retime};
    let v: Vec<_> = (0..64).map(|i| Binary64(100.1 + i as f64 / 73.)).collect();
    let mut a: Vec<_> = v.iter().enumerate().map(|(i, &b)| at(i as i64, b)).collect();
    let mut b: Vec<_> = v.iter().rev().enumerate().map(|(i, &b)| at(i as i64, b)).collect();
    a.push(at(64, Binary64(120.)));
    b.extend([at(64, Binary64(240.)), at(65, Binary64(120.))]);
    assert_eq!(PreparedMap::prepare(48_000, &a, UNLIMITED, Stop::Poll(&mut || true)).result.unwrap_err(), Failure::Cancelled);
    let m = PreparedMap::prepare(48_000, &a, UNLIMITED, Stop::Never).result.unwrap();
    let n = PreparedMap::prepare(48_000, &b, UNLIMITED, Stop::Never).result.unwrap();
    let mut count = 0;
    assert_eq!(
        m.place_in(
            &n,
            Frame(3000),
            UNLIMITED,
            Stop::Poll(&mut || {
                count += 1;
                count == 30
            })
        )
        .result,
        Err(Failure::Cancelled)
    );
    assert_eq!(Retime::prepare(&m, &n, UNLIMITED, Stop::Poll(&mut || true)).result.unwrap_err(), Failure::Cancelled);
    use transit_time_musical::Estimate;
    let expected = Estimate::placement(a.len(), b.len()).unwrap().scratch;
    let report = m.place_in(&n, Frame(3000), UNLIMITED, Stop::Never);
    assert_eq!(report.result, Ok(Frame(2988)));
    assert_eq!(report.usage.peak_bytes, expected);
    assert_eq!(report.usage.retained_bytes, 0);
    assert!(report.usage.limbs > 0);
    let visits = report.usage.rows + report.usage.limbs;
    let exact = Limits { bytes: AtMost(expected), visits: AtMost(visits) };
    assert_eq!(m.place_in(&n, Frame(3000), exact, Stop::Never).result, Ok(Frame(2988)));
    assert_eq!(m.place_in(&n, Frame(3000), Limits { visits: AtMost(visits - 1), ..exact }, Stop::Never).result, Err(Failure::WorkLimit));
    let refused = m.place_in(&n, Frame(3000), Limits { bytes: AtMost(expected - 1), ..exact }, Stop::Never);
    assert_eq!(refused.result, Err(Failure::ByteLimit));
    assert_eq!(refused.usage.peak_bytes, 0);
    assert_eq!(m.place_in(&n, Frame(3000), UNLIMITED, Stop::Never).result, Ok(Frame(2988)));
    assert_eq!(Retime::prepare(&m, &n, UNLIMITED, Stop::Never).result.unwrap().place(Frame(3000)), Ok(Frame(2988)));
}

#[test]
fn signed_wide_joint_offsets() {
    use transit_time_musical::Retime;
    let slow = 20.00000000000001;
    let fast = 80.00000000000004;
    for (first, old, new, x, want) in [(144., fast, slow, 21, 22), (72., slow, fast, 45, 43)] {
        let make = |b| PreparedMap::prepare(48_000, &[at(0, Binary64(first)), at(1, Binary64(b))], UNLIMITED, Stop::Never).result.unwrap();
        let a = make(old);
        let b = make(new);
        assert_eq!(a.place_in(&b, Frame(x), UNLIMITED, Stop::Never).result, Ok(Frame(want)));
        assert_eq!(Retime::prepare(&a, &b, UNLIMITED, Stop::Never).result.unwrap().place(Frame(x)), Ok(Frame(want)));
    }
}

#[test]
fn caller_budgets_and_long_midi_map() {
    use transit_time_musical::{Estimate, Failure, Usage};
    let events: Vec<_> = (0..260_000).map(|i| at(i * 240, Micros(400_000 + (i * 97 % 200_001) as u32))).collect();
    let estimate = Estimate::map(&events, UNLIMITED, Stop::Never).result.unwrap();
    assert_eq!(estimate.scratch, 0);
    let cost = Limits { bytes: AtMost(estimate.rows), visits: AtMost(260_000) };
    let report = PreparedMap::prepare(48_000, &events, cost, Stop::Never);
    let map = report.result.unwrap();
    assert_eq!(report.usage, Usage { rows: 260_000, limbs: 0, peak_bytes: estimate.rows, retained_bytes: estimate.rows });
    let sum: i64 = (0..260_000).map(|i| 400_000 + i * 97 % 200_001).sum();
    // Each 240-tick span lasts 3*us/250 frames at 48 kHz.
    let end = map.frame_at(Tick(260_000 * 240)).unwrap();
    assert_eq!(end.nearest, Frame((3 * sum + 125) / 250));
    assert_eq!(end.at_or_after, Frame((3 * sum + 249) / 250));
    assert_eq!(map.active_change(end.at_or_after), Ok(259_999));
    let refused = PreparedMap::prepare(48_000, &events, Limits { bytes: AtMost(estimate.rows - 1), ..cost }, Stop::Never);
    assert_eq!(refused.result.unwrap_err(), Failure::ByteLimit);
    assert_eq!(refused.usage, Usage::default());
    let refused = PreparedMap::prepare(48_000, &events, Limits { visits: AtMost(3), ..cost }, Stop::Never);
    assert_eq!(refused.result.unwrap_err(), Failure::WorkLimit);
    assert_eq!(refused.usage, Usage { rows: 3, peak_bytes: estimate.rows, ..Usage::default() });
    let cancelled = PreparedMap::prepare(48_000, &events, cost, Stop::Poll(&mut || true));
    assert_eq!(cancelled.result.unwrap_err(), Failure::Cancelled);
    assert_eq!(cancelled.usage, Usage::default());
    let mut polls = 0;
    let pre = Estimate::map(
        &events,
        UNLIMITED,
        Stop::Poll(&mut || {
            polls += 1;
            polls == 7
        }),
    );
    assert_eq!(pre.result, Err(Failure::Cancelled));
    assert_eq!(pre.usage.rows, 6);
    assert_eq!(Estimate::map(&events, Limits { visits: AtMost(259_999), ..cost }, Stop::Never).result, Err(Failure::WorkLimit));
    assert_eq!(Estimate::retime(usize::MAX, 1), Err(Error::Storage));
    assert_eq!(Estimate::placement(0, 1), Err(Error::Count));
}

#[test]
fn bulk_allowances_match_reservations() {
    use transit_time_musical::{Estimate, Failure, Retime, Usage};
    let a = fixed(Hundredths(12000));
    let b = fixed(Hundredths(24000));
    let table = Estimate::retime(1, 1).unwrap().rows;
    let r = Limits { bytes: AtMost(table), visits: AtMost(1) };
    let batch = Retime::prepare(&a, &b, r, Stop::Never);
    assert_eq!(batch.usage, Usage { peak_bytes: table, retained_bytes: table, rows: 1, limbs: 0 });
    assert_eq!(batch.result.unwrap().place(Frame(-5)), Ok(Frame(-3)));
    let refused = Retime::prepare(&a, &b, Limits { visits: AtMost(0), ..r }, Stop::Never);
    assert_eq!(refused.result.unwrap_err(), Failure::WorkLimit);
    assert_eq!(refused.usage.retained_bytes, 0);
    let refused = Retime::prepare(&a, &b, Limits { bytes: AtMost(table - 1), ..r }, Stop::Never);
    assert_eq!(refused.result.unwrap_err(), Failure::ByteLimit);
    assert_eq!(refused.usage, Usage::default());
    let fast = a.place_in(&b, Frame(8), Limits { bytes: AtMost(0), visits: AtMost(0) }, Stop::Never);
    assert_eq!(fast.result, Ok(Frame(4)));
    assert_eq!(fast.usage, Usage::default());
}
