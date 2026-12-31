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
fn malformed_headers_and_group_charges() {
    let cut = |frame, rate| Cut { frame, rate, ..Cut::default() };
    let mut buf = [Segment::default(); 4];
    let duplicate = [cut(1, Some(1)), cut(1, Some(2)), cut(1, None)];
    let outside = [cut(3, Some(1))];
    let back = [cut(1, None), cut(0, None)];
    for (cuts, limit, failure, frames, paid) in [
        (&outside[..], 0, Error::Cut, 1, 0),
        (&outside[..], 1, Error::Cut, 1, 0),
        (&back[..], 1, Error::Cut, 2, 1),
        (&duplicate[..], 2, Error::Cuts, 2, 2),
        (&duplicate[..], 3, Error::Cut, 2, 3),
    ] {
        let m = map(Request { cuts, ..request(0, 1, 3) }, Cost { cuts: limit, ..MAX }, &mut buf).unwrap();
        assert_eq!((m.failure, m.cost.frames, m.cost.cuts), (Some(failure), frames, paid));
        assert_eq!(m.cursor().frame(), u64::from(frames - 1));
    }
}

#[test]
fn charge_pieces_and_retry_every_prefix() {
    let mut buf = [Segment::default(); 10];
    let mut out = [Occurrence::default(); 32];
    let keys = [a(0), a(1), a(3), a(6), a(7)];
    let req = request(0, 2, 4);
    let idx = Index::prepare(Context { run: 9, ..req.context }, None, &keys).unwrap();
    let m = map(req, MAX, &mut buf).unwrap();
    let all = enumerate(&m, 4, &idx, ALL, &mut out).unwrap();
    let c = all.charges;
    assert_eq!((c.visits, c.searches, c.probes, c.outputs), (1, 2, 12, 4));
    assert_eq!(all.items.iter().map(|o| o.frame).collect::<Vec<_>>(), [0, 1, 2, 3]);
    let req = Request { cycle: Some(Cycle { start: a(0), end: a(8) }), ..request(7, 2, 10) };
    let keys = [a(0), a(1), a(7), a(8)];
    let idx = Index::prepare(req.context, req.cycle, &keys).unwrap();
    let m = map(req, MAX, &mut buf).unwrap();
    let c = enumerate(&m, 2, &idx, ALL, &mut out).unwrap().charges;
    assert_eq!((c.visits, c.searches, c.probes, c.outputs), (2, 3, 10, 3));
    assert!(!m.segments()[1].intervals()[0].unwrap().include_upper);
    let all = enumerate(&m, 10, &idx, ALL, &mut out).unwrap();
    for end in 0..=10 {
        let mut left = [Occurrence::default(); 32];
        let mut right = [Occurrence::default(); 32];
        let mut more = [Segment::default(); 10];
        let prefix = enumerate(&m, end, &idx, ALL, &mut left).unwrap();
        let retry =
            map(Request { first: end, frames: 10 - end as u32, entry: Entry::Continue(m.prefix(end).unwrap()), ..req }, MAX, &mut more).unwrap();
        let tail = enumerate(&retry, 10, &idx, ALL, &mut right).unwrap();
        assert_eq!([prefix.items, tail.items].concat(), all.items);
        assert_eq!(retry.cursor(), m.cursor());
    }
}

#[test]
fn activation_frame_owns_the_approach() {
    let req = Request { cycle: Some(Cycle { start: a(2), end: a(5) }), ..request(0, 3, 2) };
    let keys = [a(1), a(2)];
    let idx = Index::prepare(req.context, req.cycle, &keys).unwrap();
    let mut buf = [Segment::default(); 2];
    let m = map(req, MAX, &mut buf).unwrap();
    assert_eq!(m.failure, None);
    let mut out = [Occurrence::default(); 2];
    let matches = enumerate(&m, 2, &idx, ALL, &mut out).unwrap();
    assert_eq!(matches.items, [Occurrence { frame: 1, lap: 0, index: 0 }, Occurrence { frame: 1, lap: 0, index: 1 }]);
}

#[test]
fn exact_sample_at_grid_join_retains_its_number() {
    let mut slots = [Stretch::default(); 2];
    let mut h = History::new(&mut slots, 0, 0, 0).unwrap();
    let mut buf = [Segment::default(); 1];
    let first = map(request(0, 1, 8), MAX, &mut buf).unwrap();
    h.played(0, first.segments()[0], None, 8).unwrap();
    let anchor = Anchor::sample(77, 8, true).unwrap();
    let req = Request { first: 8, entry: Entry::Fresh { anchor, rate: 1, bound: None }, ..request(0, 1, 1) };
    let next = map(req, MAX, &mut buf).unwrap();
    h.played(0, next.segments()[0], None, 9).unwrap();
    let Lookup::Played { value, .. } = h.lookup(0, 8).unwrap() else { panic!() };
    assert_eq!(value.position.address, anchor);
}

#[test]
fn approach_bound_and_cycle_revision() {
    let mut buf = [Segment::default(); 8];
    let req = Request { cycle: Some(Cycle { start: a(2), end: a(5) }), ..request(0, 1, 7) };
    let keys = [a(1), a(2)];
    let idx = Index::prepare(req.context, req.cycle, &keys).unwrap();
    let m = map(req, MAX, &mut buf).unwrap();
    let mut out = [Occurrence::default(); 8];
    assert_eq!(enumerate(&m, 3, &idx, ALL, &mut out).unwrap().items.len(), 2);
    assert_eq!(m.cursor().last_rendered().unwrap().lap, 1);
    let changed = Request {
        first: 7,
        frames: 1,
        entry: Entry::ChangeCycle(m.cursor()),
        context: Context { cycle_revision: 1, ..req.context },
        cycle: None,
        cuts: &[],
    };
    let m = map(changed, MAX, &mut buf).unwrap();
    assert_eq!(m.cursor().last_rendered().unwrap().lap, 0);
    assert!(matches!(enumerate(&m, 8, &idx, ALL, &mut out), Err(Error::Identity)));
    let cuts = [Cut { frame: 1, rate: Some(4), ..Cut::default() }];
    let bounded = Request { cuts: &cuts, entry: Entry::Fresh { anchor: a(0), rate: 1, bound: Some(2) }, ..request(0, 1, 5) };
    let m = map(bounded, MAX, &mut buf).unwrap();
    assert_eq!(m.cursor().next_due().phase, 2);
}

#[test]
fn history_requires_committed_end() {
    let mut buf = [Segment::default(); 1];
    let m = map(request(0, 1, 8), MAX, &mut buf).unwrap();
    let keys: Vec<_> = (0..8).map(a).collect();
    let idx = Index::prepare(Context::default(), None, &keys).unwrap();
    let mut out = [Occurrence::default(); 3];
    let end = enumerate(&m, 8, &idx, ALL, &mut out).unwrap().end;
    assert_eq!(end, 3);
    let mut slots = [Stretch::default(); 2];
    let mut h = History::new(&mut slots, 1, 0, 0).unwrap();
    assert!(matches!(h.played(1, m.segments()[0], None, end), Err(Error::Range)));
    assert_eq!(h.lookup(1, 5), Ok(Lookup::NotYet));
    let seg = m.prefix_segments(end).unwrap().next().unwrap();
    assert!(matches!(h.played(0, seg, None, end), Err(Error::Identity)));
    h.played(1, seg, None, end).unwrap();
    let retry = map(Request { first: end, entry: Entry::Continue(m.prefix(end).unwrap()), ..request(0, 1, 5) }, MAX, &mut buf).unwrap();
    assert_eq!(h.played(1, retry.segments()[0], None, 8).unwrap().entry.first, 0);
}

#[test]
fn rotated_search_respects_stopped_intervals() {
    let mut slots = [Stretch::default(); 3];
    let mut h = History::new(&mut slots, 0, 0, 0).unwrap();
    let mut buf = [Segment::default(); 1];
    for first in [0, 2] {
        let req = Request { first, ..request(0, 1, 1) };
        let m = map(req, MAX, &mut buf).unwrap();
        h.played(0, m.segments()[0], None, first + 1).unwrap();
        h.stopped(0, 0, first + 1, first + 2).unwrap();
    }
    assert_eq!(h.lookup(0, 2).map(|v| matches!(v, Lookup::Played { first: 2, .. })), Ok(true));
}

#[test]
fn each_history_boundary_survives_ring_rotation() {
    let mut slots = [Stretch::default(); 5];
    let mut h = History::new(&mut slots, 1, 0, 0).unwrap();
    let mut buf = [Segment::default(); 1];
    let mut r = request(0, 1, 1);
    let mut phase = 0;
    let mut rate = 1;
    for f in 0..30_u64 {
        r.first = f;
        match f % 5 {
            1 => r.context.run += 1,
            2 => r.context.revision += 1,
            3 => rate += 1,
            _ => {}
        }
        let anchor = if f % 5 == 4 { Anchor::sample(77, phase, false).unwrap() } else { a(phase) };
        r.entry = Entry::Fresh { anchor, rate, bound: None };
        let m = map(r, MAX, &mut buf).unwrap();
        let commit = h.played(1, m.segments()[0], Some(f / 5), f + 1).unwrap();
        assert_eq!(commit.entry.first, f);
        assert_eq!(commit.evicted.map(|x| x.first), f.checked_sub(5));
        if f % 5 == 4 {
            let Lookup::Played { value, .. } = h.lookup(1, f).unwrap() else { panic!() };
            assert_eq!(value.position.address, anchor);
        }
        for i in 0..=f {
            let got = h.lookup(1, i).unwrap();
            if i + 5 <= f { assert_eq!(got, Lookup::Gone) } else { assert!(matches!(got,Lookup::Played{first,..} if first==i)) }
        }
        phase += rate;
    }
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
    h.played(3, first.segments()[0], None, 1).unwrap();
    r.first = 1;
    r.entry = Entry::Fresh { anchor: a(G + 2), rate: 1, bound: None };
    let second = map(r, MAX, &mut buf).unwrap();
    let commit = h.played(3, second.segments()[0], None, 2).unwrap();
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
        let commit = h.played(3, m.segments()[0], Some(f / 2), f + 1).unwrap();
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
                assert!(h.played(1, s, None, m.cursor().frame()).unwrap().evicted.is_none())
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
    let r = Request { entry: Entry::Fresh { anchor: sample, rate: 8, bound: None }, ..r };
    assert_eq!(map(r, MAX, &mut buf).unwrap().failure, Some(Error::Cycle));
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
