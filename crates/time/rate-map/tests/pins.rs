use transit_time_rate_map::{events::*, grid::*, history::*, *};
const MAX: Cost = Cost { frames: u32::MAX, cuts: u32::MAX, segments: u32::MAX };
const ALL: Budget = Budget { visits: u32::MAX, searches: u32::MAX, probes: u32::MAX, outputs: u32::MAX };
fn a(x: i128) -> Anchor {
    Anchor::tick_code(x).unwrap()
}
fn request(x: i128, d: i128, n: u32) -> Request<'static> {
    Request { context: Context::default(), first: 0, frames: n, cycle: None, cuts: &[], entry: Entry::Fresh { anchor: a(x), rate: d, bound: None } }
}

#[test]
fn ingress() {
    assert_eq!(exact(0.25, Unit::Pulses), Ok(10 * G));
    assert_eq!(exact(f64::from_bits(1), Unit::Ticks), Err(Error::OffGrid));
    assert_eq!(exact(f64::MAX, Unit::Ticks), Err(Error::Range));
    assert_eq!(exact(-0.0, Unit::Ticks), Ok(0));
    assert_eq!(quantize(1.5 / G as f64, Unit::Ticks).unwrap().code, 2);
    assert_eq!(quantize(-0.5 / G as f64, Unit::Ticks).unwrap().code, 0);
    assert_eq!(ticks(-(G + 1)), Ok(-1.));
}

#[test]
fn wrap_both_pieces_or_neither() {
    let mut r = request(7, 2, 6);
    r.cycle = Some(Cycle { start: a(0), end: a(8) });
    let mut storage = [Segment::default(); 8];
    let m = map(r, MAX, &mut storage).unwrap();
    let c = m.prefix(1).unwrap();
    assert!(c.pending_wrap());
    assert_eq!(c.last_rendered().unwrap().lap, 0);
    assert_eq!(c.next_due().address, a(1));
    let keys = [a(0), a(1), a(1), a(4), Anchor::sample(1, 8, false).unwrap(), a(8)];
    let index = Index::prepare(r.context, r.cycle, &keys).unwrap();
    let mut full = [Occurrence::default(); 32];
    let all = enumerate(&m, 6, &index, ALL, &mut full).unwrap();
    let first: Vec<_> = all.before(2).unwrap().iter().map(|x| (x.frame, x.lap, x.index)).collect();
    assert_eq!(first, [(1, 0, 4), (1, 1, 0), (1, 1, 1), (1, 1, 2)]);
    for cap in 0..=all.items.len() {
        let mut other = [Occurrence::default(); 32];
        let slice = enumerate(&m, 6, &index, ALL, &mut other[..cap]).unwrap();
        assert_eq!(slice.items, all.before(slice.end).unwrap());
        if cap < 4 {
            assert_eq!(slice.end, 1)
        }
    }
    for probes in 0..=all.charges.probes {
        let mut other = [Occurrence::default(); 32];
        let slice = enumerate(&m, 6, &index, Budget { probes, ..ALL }, &mut other).unwrap();
        assert_eq!(slice.items, all.before(slice.end).unwrap());
    }
    let mut changed = r;
    changed.cycle = None;
    changed.context.cycle_revision = 1;
    changed.first = 1;
    changed.entry = Entry::ChangeCycle(c);
    let mut buf = [Segment::default(); 1];
    let m = map(changed, MAX, &mut buf).unwrap();
    assert_eq!(m.segments()[0].position(1).unwrap().address, a(9));
}

#[test]
fn fresh_sample_hold_and_cut() {
    let anchor = Anchor::sample(1, 10, false).unwrap();
    let cuts = [Cut { frame: 2, rate: Some(2), ..Cut::default() }, Cut { frame: 2, bound: Some(Some(11)), ..Cut::default() }];
    let r = Request { cuts: &cuts, entry: Entry::Fresh { anchor, rate: 0, bound: None }, ..request(0, 0, 6) };
    let mut buf = [Segment::default(); 5];
    let m = map(r, MAX, &mut buf).unwrap();
    assert_eq!(m.failure, None);
    assert_eq!(m.segments()[1].labels(), 0..2);
    assert_eq!(m.segments()[2].arrivals(), (true, false));
    let keys = [anchor, a(10), a(11), a(12)];
    let idx = Index::prepare(r.context, None, &keys).unwrap();
    let mut out = [Occurrence::default(); 4];
    let all = enumerate(&m, 6, &idx, ALL, &mut out).unwrap();
    let frames: Vec<_> = all.items.iter().map(|event| event.frame).collect();
    assert_eq!(frames, [0, 3, 3]);
    let mut scratch = [Segment::default(); 2];
    let partial = map(r, MAX, &mut scratch).unwrap();
    assert_eq!(partial.cursor(), m.prefix(3).unwrap());
    assert_eq!(partial.failure, Some(Error::Segments));
    assert!(partial.cursor().pending_bound());
}

#[test]
fn a_single_code_discontinuity_does_not_coalesce() {
    let mut slots = [Stretch::default(); 1];
    let mut h = History::new(&mut slots, 3, 0, 0).unwrap();
    let mut buf = [Segment::default(); 1];
    let mut r = request(G, 1, 1);
    let first = map(r, MAX, &mut buf).unwrap();
    h.played(3, first.segments()[0], None).unwrap();
    r.first = 1;
    r.entry = Entry::Fresh { anchor: a(G + 2), rate: 1, bound: None };
    let second = map(r, MAX, &mut buf).unwrap();
    let commit = h.played(3, second.segments()[0], None).unwrap();
    assert!(commit.evicted.is_some());
    assert_eq!(h.lookup(3, 0), Ok(Lookup::Gone));
}

#[test]
fn full_ring_keeps_lap_and_part_boundaries() {
    let mut slots = [Stretch::default(); 2];
    let mut h = History::new(&mut slots, 3, 0, 0).unwrap();
    let mut buf = [Segment::default(); 1];
    let mut r = request(0, 1, 1);
    r.cycle = Some(Cycle { start: a(0), end: a(4) });
    for f in 0..12 {
        let m = map(r, MAX, &mut buf).unwrap();
        let commit = h.played(3, m.segments()[0], Some(f / 2)).unwrap();
        assert_eq!(commit.entry.first, f - f % 2);
        assert_eq!(commit.evicted.is_some(), f >= 4 && f % 2 == 0);
        let found = h.lookup(3, f).unwrap();
        assert!(matches!(found, Lookup::Played { .. }));
        let Lookup::Played { value, .. } = found else { unreachable!() };
        assert_eq!(value.position.lap, f / 4);
        assert_eq!(value.position.address.code(), i128::from(f % 4));
        assert_eq!(h.lookup(3, f + 1), Ok(Lookup::NotYet));
        r.first += 1;
        r.entry = Entry::Continue(m.cursor());
    }
    assert_eq!(h.lookup(3, 7), Ok(Lookup::Gone));
}

#[test]
fn partition_and_history() {
    for size in [16, 1024] {
        let mut slots = [Stretch::default(); 2];
        let mut h = History::new(&mut slots, 1, 0, 0).unwrap();
        let mut r = request(0, 1, size);
        r.cycle = Some(Cycle { start: a(10), end: a(20_000) });
        let mut buf = [Segment::default(); 2];
        while r.first < 4096 {
            let m = map(r, MAX, &mut buf).unwrap();
            assert_eq!(m.failure, None);
            for &s in m.segments() {
                assert!(h.played(1, s, None).unwrap().evicted.is_none())
            }
            r.first += u64::from(size);
            r.entry = Entry::Continue(m.cursor());
        }
        for f in (4096..102400).step_by(size as usize) {
            h.stopped(1, 0, f, f + u64::from(size)).unwrap();
        }
        for f in 0..4096 {
            let Lookup::Played { first: 0, end: 4096, value } = h.lookup(1, f).unwrap() else { panic!() };
            assert_eq!(value.position.active, f >= 10);
            assert_eq!(value.position.phase, i128::from(f));
        }
        assert_eq!(h.lookup(1, 4096), Ok(Lookup::Stopped { first: 4096, end: 102400 }));
        assert_eq!(h.lookup(1, 102400), Ok(Lookup::NotYet));
        assert_eq!(h.lookup(2, 0), Err(Error::Identity));
        assert_eq!(h.stopped(1, 1, 102400, 102401), Err(Error::Identity));
        h.reset(2, 0, u64::MAX - 2).unwrap();
        h.stopped(2, 0, u64::MAX - 2, u64::MAX).unwrap();
        assert_eq!(h.lookup(2, 0), Ok(Lookup::Gone));
        assert_eq!(h.lookup(2, u64::MAX), Ok(Lookup::NotYet));
    }
}

#[test]
fn off_grid_just_below_end_holds_without_wrapping() {
    let sample = Anchor::sample(99, 8, false).unwrap();
    let r =
        Request { cycle: Some(Cycle { start: a(0), end: a(8) }), entry: Entry::Fresh { anchor: sample, rate: 0, bound: None }, ..request(0, 0, 3) };
    let mut buf = [Segment::default(); 1];
    let m = map(r, MAX, &mut buf).unwrap();
    assert_eq!(m.failure, None);
    assert_eq!(m.cursor().next_due().lap, 0);
    assert_eq!(m.cursor().next_due().address, sample);
    let keys = [sample, a(8)];
    let idx = Index::prepare(r.context, r.cycle, &keys).unwrap();
    let mut out = [Occurrence::default(); 3];
    let all = enumerate(&m, 3, &idx, ALL, &mut out).unwrap();
    assert_eq!(all.items, &[Occurrence { frame: 0, lap: 0, index: 0 }]);
}

#[test]
fn two_short_laps_and_one_code() {
    let len = (G + 9599) / 9600;
    let mut r = request(0, len, 4);
    r.cycle = Some(Cycle { start: Anchor::sample(0, 0, true).unwrap(), end: Anchor::sample(1, len, false).unwrap() });
    let cut = [Cut { frame: 2, rate: Some(1), ..Cut::default() }];
    r.cuts = &cut;
    let mut buf = [Segment::default(); 5];
    let m = map(r, MAX, &mut buf).unwrap();
    let keys = [a(0), a(1), a(len)];
    let idx = Index::prepare(r.context, r.cycle, &keys).unwrap();
    let mut out = [Occurrence::default(); 16];
    let all = enumerate(&m, 4, &idx, ALL, &mut out).unwrap();
    assert_eq!(all.items.last(), Some(&Occurrence { frame: 3, lap: 2, index: 1 }));
    assert_eq!(all.items.len(), 6);
}
