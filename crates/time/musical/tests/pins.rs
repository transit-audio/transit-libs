use transit_time_musical::{
    Change, Error, Frame, PreparedMap, Projection,
    Tempo::{self, *},
    Tick,
};

fn at(t: i64, tempo: Tempo) -> Change {
    Change { tick: Tick(t), tempo }
}
fn fixed(tempo: Tempo) -> PreparedMap {
    PreparedMap::prepare(48_000, &[at(0, tempo)]).unwrap()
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
        let map = PreparedMap::prepare(48_000, &[at(0, Binary64(tempo)), at(tick, Binary64(120.))]).unwrap();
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
    let split = PreparedMap::prepare(48_000, &(0..=10_000).map(|i| at(i, Binary64(120.1))).collect::<Vec<_>>()).unwrap();
    for t in -500..=10_010 {
        let x = map.frame_at(Tick(t)).unwrap();
        assert_eq!(split.frame_at(Tick(t)), Ok(x));
        assert_eq!(split.tick_at(x.nearest).unwrap().nearest, Tick(t));
        assert_eq!(split.tick_at(x.at_or_after).unwrap().at_or_before, Tick(t));
    }
}

#[test]
fn coincident_changes_and_frame_round_trip() {
    let map = PreparedMap::prepare(8000, &[at(0, Binary64(1000.)), at(1, Binary64(1000.)), at(2, Binary64(800.))]).unwrap();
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
    let map = PreparedMap::prepare(48_000, &events).unwrap();
    let f = Frame(72_000);
    assert_eq!(map.frame_at(Tick(t)), Ok(Projection { at_or_before: f, at_or_after: f, nearest: f }));
    assert_eq!(map.tick_at(f).unwrap().at_or_after, Tick(t));
}

#[test]
fn rejects_invalid_maps_and_out_of_domain_results() {
    let zero = at(0, Binary64(120.));
    let err = |hz, c: &[Change]| PreparedMap::prepare(hz, c).unwrap_err();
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
    assert_eq!(err(8000, &vec![zero; 10_002]), Error::Count);
    assert_eq!(err(8000, &[zero, zero]), Error::Order);
    assert_eq!(err(8000, &[at(1, zero.tempo)]), Error::Order);
    assert_eq!(err(768_000, &[zero, at(1 << 41, zero.tempo)]), Error::Range);
    let map = PreparedMap::prepare(8000, &[at(0, Binary64(1000.))]).unwrap();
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
