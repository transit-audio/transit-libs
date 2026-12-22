use super::{ALLOC, Region};
use std::hint::black_box;
use transit_time_musical::{
    Change, Frame, Limit, Limits, PreparedMap, Stop, Tempo, Tick,
    meter::{Grid, MeterChange, Signature},
};

pub(super) fn check() {
    const COUNT: usize = 4096;
    const GAP: i64 = 60_000_000;
    let limits = Limits { bytes: Limit::Unlimited, visits: Limit::Unlimited };
    let meters: Vec<_> =
        (0..COUNT).map(|i| MeterChange { tick: Tick(i as i64 * GAP), signature: Signature { numerator: 1, denominator: 64 } }).collect();
    let tempos: Vec<_> = meters.iter().map(|row| Change { tick: row.tick, tempo: Tempo::Hundredths(100_000) }).collect();
    let tempo = PreparedMap::prepare(8000, &tempos, limits, Stop::Never).result.unwrap();
    let prep = Region::new(ALLOC);
    let report = Grid::prepare(tempo, &meters, limits, Stop::Never);
    let grid = report.result.unwrap();
    let payload = prep.change();
    assert_eq!(report.usage.rows, COUNT as u128);
    assert!(report.usage.peak_bytes >= report.usage.retained_bytes);
    assert!(report.usage.retained_bytes > 0);
    assert_eq!(payload.bytes_allocated - payload.bytes_deallocated, report.usage.retained_bytes);
    let reads = Region::new(ALLOC);
    let g = black_box(&grid);
    for t in [-60, -1, 0, 1, GAP, GAP * (COUNT as i64 - 1)] {
        let p = black_box(g.position(Tick(t)).unwrap());
        assert_eq!(black_box(g.tick(p.bar, p.beat, p.tick).unwrap()), Tick(t));
        let projection = black_box(g.bar_frames(p.bar).unwrap());
        let f = projection.at_or_after;
        black_box(g.tempo().frame_at(Tick(t)).unwrap());
        black_box(g.tempo().tick_at(f).unwrap());
        black_box(g.tempo().active_change(f).unwrap());
        black_box(g.containing(f).unwrap());
        black_box(g.nearest(f).unwrap());
    }
    let (seed, mut all) = g.changes(Frame(-1), Frame(1 << 40)).unwrap();
    assert_eq!((seed.tempo, seed.meter), (0, 0));
    for i in 1..COUNT {
        let event = black_box(all.next().unwrap());
        assert_eq!(event.frame, Frame(i as i64 * GAP / 2));
        assert!(event.tempo && event.meter);
        assert_eq!((event.active.tempo, event.active.meter), (i, i));
    }
    assert!(black_box(all.next()).is_none());
    for f in [0, GAP / 2, 1 << 40] {
        let (seed, mut empty) = g.changes(Frame(f), Frame(f)).unwrap();
        black_box(seed);
        assert!(black_box(empty.next()).is_none());
    }
    assert!(black_box(g.changes(Frame(1), Frame(0))).is_err());
    assert!(black_box(g.position(Tick(i64::MAX))).is_err());
    assert!(black_box(g.tick(1, 0, 0)).is_err());
    assert!(black_box(g.bar_frames(i64::MIN)).is_err());
    assert!(black_box(g.containing(Frame(i64::MIN))).is_err());
    assert!(black_box(g.nearest(Frame(i64::MAX))).is_err());
    let stats = reads.change();
    assert_eq!(stats.allocations, 0);
    assert_eq!(stats.deallocations, 0);
    assert_eq!(stats.reallocations, 0);
    assert_eq!(stats.bytes_allocated, 0);
    assert_eq!(stats.bytes_deallocated, 0);
    black_box(&grid);
}
