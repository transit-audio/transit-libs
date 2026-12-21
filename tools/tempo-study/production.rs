use transit_time_musical::{Limit::Unlimited, Limits, Stop};
const UNLIMITED: Limits = Limits { bytes: Unlimited, visits: Unlimited };
use super::{ALLOC, Event, Instant, Mode, Region, Row, Source, at_frame, at_tick, black_box, events, prepare, rate, stats};
use transit_time_musical::{Change, Frame, PreparedMap, Tempo, Tick};

fn changes(data: &[Event]) -> Vec<Change> {
    data.iter()
        .map(|e| Change {
            tick: Tick(e.tick),
            tempo: match e.source {
                Source::Binary(b) => Tempo::Binary64(b),
                Source::Hundredths(h) => Tempo::Hundredths(h),
                Source::Micros(us) => Tempo::Micros(us),
            },
        })
        .collect()
}

// The oracle checks the corresponding dump independently with Fraction.
pub(super) fn check(name: &str, data: &[Event], rows: &[Row]) {
    let map = PreparedMap::prepare(rate(name), &changes(data), UNLIMITED, Stop::Never).result.unwrap();
    for row in rows {
        for offset in -1..=1 {
            let t = row.tick + offset;
            let f = row.due + offset;
            let a = map.frame_at(Tick(t)).unwrap();
            let b = map.tick_at(Frame(f)).unwrap();
            let x = at_tick(rows, t).frame(t).unwrap();
            let y = at_frame(rows, f).tick(f).unwrap();
            assert_eq!((a.at_or_before.0, a.at_or_after.0, a.nearest.0), (x.floor, x.ceil, x.nearest), "{name} tick {t}");
            assert_eq!((b.at_or_before.0, b.at_or_after.0, b.nearest.0), (y.floor, y.ceil, y.nearest), "{name} frame {f}");
            assert_eq!(map.active_change(Frame(f)).unwrap(), rows.partition_point(|s| s.due <= f).saturating_sub(1), "{name} active {f}");
        }
    }
}

pub(super) fn bench(name: &str) {
    let data = events(name);
    let study = prepare(rate(name), &data, Mode::Hybrid).unwrap();
    let rows = &study.rows;
    let input = changes(&data);
    let start = Region::new(ALLOC);
    let map = PreparedMap::prepare(rate(name), &input, UNLIMITED, Stop::Never).result.unwrap();
    let mem = start.change();
    assert_eq!(mem.reallocations, 0);
    let live = mem.bytes_allocated - mem.bytes_deallocated;
    let query = |map: &PreparedMap, i: usize| {
        let r = &rows[(i * 7919) % rows.len()];
        let a = map.frame_at(Tick(r.tick + (i % 5) as i64 - 2)).unwrap();
        let b = map.tick_at(Frame(r.due + (i % 5) as i64 - 2)).unwrap();
        black_box((a, b));
        a.nearest.0 ^ b.at_or_after.0
    };
    let reg = Region::new(ALLOC);
    for i in 0..100_000 {
        black_box(query(&map, i));
        black_box(map.active_change(Frame(i as i64)).unwrap());
    }
    for bad in [i64::MIN, i64::MAX] {
        assert!(map.active_change(Frame(bad)).is_err());
        assert!(map.frame_at(Tick(bad)).is_err());
        assert!(map.tick_at(Frame(bad)).is_err());
    }
    let calls = reg.change();
    assert_eq!((calls.allocations, calls.deallocations, calls.reallocations), (0, 0, 0));
    let reps = match name {
        "single" => 10_000,
        "mixed" => 100,
        _ => 1,
    };
    let mut prep = vec![];
    let mut pair = vec![];
    for _ in 0..9 {
        let t = Instant::now();
        for _ in 0..reps {
            black_box(PreparedMap::prepare(rate(name), black_box(&input), UNLIMITED, Stop::Never).result.unwrap());
        }
        prep.push(t.elapsed().as_secs_f64() * 1e6 / reps as f64);
        let t = Instant::now();
        for i in 0..100_000 {
            black_box(query(black_box(&map), i));
        }
        pair.push(t.elapsed().as_secs_f64() * 1e9 / 100_000.);
    }
    println!(
        "{name} mode=production live={live} peak={} allocs={} prep_us={} pair_ns={}",
        mem.bytes_allocated,
        mem.allocations,
        stats(prep),
        stats(pair)
    );
}
