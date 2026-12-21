//! Isolate the allocator and timer from the test runner.
#![forbid(unsafe_code)]
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use std::{alloc::System, hint::black_box, mem::size_of, time::Instant};
use transit_time_device_clock::{Direction, Estimator, Key, Observation, Quality, Reading, Snapshot, Update};

#[global_allocator]
static COUNTER: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;
const KEY: Key = Key { generation: 3, domain: 1, direction: Direction::Output };

fn point(i: u64, moved: bool) -> Observation {
    let ns = i * 40_000_000;
    Observation {
        key: KEY,
        first_frame: i * 1_920,
        frames: 1_920,
        nominal_hz: 48_000,
        host_ns: ns + if moved { 20_000_000 } else { 0 },
        backend_callback_ns: ns as i64,
        backend_frame_ns: ns as i64 + 1_000_000,
        quality: Quality::BackendEstimate,
        source_uncertainty_ns: None,
        discontinuity: false,
    }
}

fn full() -> Estimator {
    let mut fit = Estimator::new(KEY);
    for i in 0..64 {
        fit.update(point(i, false));
    }
    assert_eq!(fit.len(), 64);
    fit
}

fn measure(name: &str, mut batch: impl FnMut() -> f64) {
    batch();
    let mut times: [f64; 21] = std::array::from_fn(|_| batch());
    times.sort_by(f64::total_cmp);
    let median = times[10];
    let mut mad = times.map(|v| (v - median).abs());
    mad.sort_by(f64::total_cmp);
    println!("{name} ns min/median/MAD {:.2}/{median:.2}/{:.2}", times[0], mad[10]);
}

fn main() {
    let control = Region::new(COUNTER);
    drop(black_box(vec![0u8; 32]));
    let stats = control.change();
    assert!(stats.allocations > 0 && stats.deallocations > 0);

    let region = Region::new(COUNTER);
    let mut fit = full();
    let map = fit.snapshot().unwrap();
    let frame = point(63, false).first_frame;
    let now = point(63, false).host_ns;
    let host = map.frame_to_host(KEY, black_box(frame), now).unwrap().value;
    assert_eq!(map.host_to_frame(KEY, host, now).unwrap().value, frame);
    assert!(map.host_to_frame(KEY, host, 0).is_err());
    for i in 64..67 {
        assert!(matches!(fit.update(point(i, true)), Update::Rejected(_)));
    }
    assert_eq!(fit.update(point(67, true)), Update::Fitted);
    assert_eq!(fit.counts().discontinuities, 1);
    assert_eq!(fit.len(), 4);
    let stats = region.change();
    assert_eq!((stats.allocations, stats.reallocations, stats.deallocations), (0, 0, 0));
    println!("allocation/reallocation/free 0/0/0");
    println!("bytes estimator={} snapshot={} reading={}", size_of::<Estimator>(), size_of::<Snapshot>(), size_of::<Reading>());

    for forward in [true, false] {
        measure(if forward { "frame to host" } else { "host to frame" }, || {
            let start = Instant::now();
            for i in 0..32_768 {
                let result = if forward {
                    black_box(&map).frame_to_host(KEY, frame - i, now)
                } else {
                    black_box(&map).host_to_frame(KEY, host - i * 20_000, now)
                };
                black_box(result.unwrap());
            }
            start.elapsed().as_secs_f64() * 1e9 / 32_768.
        });
    }
    measure("rolling fit", || {
        let mut fit = full();
        let start = Instant::now();
        for i in 64..1_088 {
            assert_eq!(black_box(&mut fit).update(black_box(point(i, false))), Update::Fitted);
        }
        start.elapsed().as_secs_f64() * 1e9 / 1_024.
    });
    measure("step and refit", || {
        let mut states: Vec<_> = (0..64)
            .map(|_| {
                let mut fit = full();
                for i in 64..67 {
                    fit.update(point(i, true));
                }
                fit
            })
            .collect();
        let start = Instant::now();
        for state in &mut states {
            assert_eq!(black_box(state).update(black_box(point(67, true))), Update::Fitted);
        }
        start.elapsed().as_secs_f64() * 1e9 / states.len() as f64
    });
}
