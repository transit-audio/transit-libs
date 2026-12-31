//! Release throughput probe. Storage is reserved before measurement.
use std::{hint::black_box, time::Instant};
use transit_time_rate_map::{events::*, history::*, *};

fn measure(iterations: usize, mut action: impl FnMut()) -> [u128; 3] {
    let mut v = [0; 9];
    for x in &mut v {
        let now = Instant::now();
        for _ in 0..iterations {
            action()
        }
        *x = now.elapsed().as_nanos() / iterations as u128;
    }
    v.sort();
    [v[0], v[4], v[8]]
}
fn main() {
    println!(
        "bytes segment={} occurrence={} stretch={} slots4096={}",
        size_of::<Segment>(),
        size_of::<Occurrence>(),
        size_of::<Stretch>(),
        4096 * size_of::<Stretch>()
    );
    let mut slots = vec![Stretch::default(); 4096];
    let mut history = History::new(&mut slots, 0, 0, 0).unwrap();
    let a = |x| Anchor::tick_code(x).unwrap();
    let cost = Cost { frames: 1024, cuts: 0, segments: 1024 };
    let budget = Budget { visits: u32::MAX, searches: u32::MAX, probes: u32::MAX, outputs: u32::MAX };
    let mut buf = vec![Segment::default(); 1024];
    let mut out = vec![Occurrence::default(); 1024];
    for frames in [64, 256, 1024] {
        for case in ["sparse", "dense", "hold", "wrap"] {
            let cycle = (case == "wrap").then(|| Cycle { start: a(0), end: a(8) });
            let keys: Vec<_> = (0..1024).step_by(if case == "sparse" { 64 } else { 1 }).map(a).collect();
            let context = Context::default();
            let idx = Index::prepare(context, cycle, &keys).unwrap();
            let entry = Entry::Fresh { anchor: a(0), rate: i128::from(case != "hold"), bound: None };
            let req = Request { context, cycle, first: 0, frames, entry, cuts: &[] };
            let mapping = measure(100, || {
                black_box(map(black_box(req), cost, &mut buf).unwrap().cursor());
            });
            let m = map(req, cost, &mut buf).unwrap();
            assert!(m.failure.is_none());
            for readers in [1, 100] {
                let timing = measure(1 + 1000 / readers, || {
                    for _ in 0..readers {
                        let result = enumerate(black_box(&m), u64::from(frames), black_box(&idx), budget, &mut out).unwrap();
                        assert!(result.failure.is_none());
                        black_box(result.items);
                    }
                });
                println!("{case} frames={frames} readers={readers} ns min/median/max map={mapping:?} enumerate={timing:?}");
            }
        }
    }
    let mut f = 0;
    let mut req = Request {
        context: Context::default(),
        cycle: None,
        first: 0,
        frames: 1,
        entry: Entry::Fresh { anchor: a(0), rate: 1, bound: None },
        cuts: &[],
    };
    let append = measure(4096, || {
        let m = map(req, cost, &mut buf).unwrap();
        black_box(history.played(0, m.segments()[0], Some(f), f + 1).unwrap());
        req.entry = Entry::Continue(m.cursor());
        f += 1;
        req.first = f;
    });
    let mut pos = 0;
    let lookup = measure(4096, || {
        pos = (pos + 1031) % 4096;
        black_box(history.lookup(0, f - 4096 + pos).unwrap());
    });
    println!("full ring ns min/median/max map_one_append={append:?} lookup={lookup:?}");
    for hz in [48_000, 44_100] {
        // 120 BPM, 960 ticks per quarter. Nearest grid code.
        let rate = (1920 * G + hz / 2) / hz;
        let context = Context::default();
        let lists: Vec<Vec<_>> = (0..100).map(|r| (0..1024).map(|i| a(i * rate - r)).collect()).collect();
        let preparation = measure(100, || {
            black_box(Index::prepare(context, None, black_box(&lists[0])).unwrap());
        });
        let indexes: Vec<_> = lists.iter().map(|list| Index::prepare(context, None, list).unwrap()).collect();
        println!("hz={hz} prepare_1024 ns min/median/max={preparation:?}");
        for frames in [64, 256, 1024] {
            for readers in [1, 100] {
                let mut frame = 0;
                let mut history = History::new(&mut slots, 0, 0, 0).unwrap();
                let fill = measure(1 + 1000 / readers, || {
                    // Repeat a fresh selection with a new run. History stays live.
                    let req = Request {
                        context: Context { run: frame, ..context },
                        cycle: None,
                        first: frame,
                        frames,
                        entry: Entry::Fresh { anchor: a(0), rate, bound: None },
                        cuts: &[],
                    };
                    let m = map(black_box(req), cost, &mut buf).unwrap();
                    assert!(m.failure.is_none());
                    let end = frame + u64::from(frames);
                    for idx in &indexes[..readers] {
                        let result = enumerate(&m, end, black_box(idx), budget, &mut out).unwrap();
                        assert_eq!(result.end, end);
                        black_box(result.items);
                    }
                    for &s in m.segments() {
                        black_box(history.played(0, s, None, end).unwrap());
                    }
                    frame = end;
                });
                println!("hz={hz} frames={frames} distinct={readers} map_enumerate_commit ns min/median/max={fill:?}");
            }
        }
    }
}
