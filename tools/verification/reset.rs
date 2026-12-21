//! Isolated process so test-runner allocations cannot affect the counter.
#![forbid(unsafe_code)]
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use std::{alloc::System, hint::black_box, time::Instant};
use transit_audio_loudness::Integrated;

#[global_allocator]
static ALLOC: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

fn check<const N: usize>() {
    let mut meter = Integrated::new(1_000, [1.; N]).unwrap();
    for _ in 0..577 {
        meter.push(&[0.25; N]);
    }
    let mut bad = [1.; N];
    bad[N - 1] = f32::INFINITY;
    black_box(&meter);
    let region = Region::new(ALLOC);
    assert!(!meter.reset_with_weights(black_box(bad)));
    black_box(&meter);
    assert!(meter.reset_with_weights(black_box([1.; N])));
    black_box(&meter);
    assert!(meter.reset_with_weights(black_box([0.; N])));
    black_box(&meter);
    let stats = region.change();
    assert_eq!((stats.allocations, stats.reallocations, stats.deallocations), (0, 0, 0));
}

fn report<const N: usize>(name: &str, mut times: [f64; N]) {
    times.sort_by(f64::total_cmp);
    let median = times[N / 2];
    let mut dev = times.map(|t| (t - median).abs());
    dev.sort_by(f64::total_cmp);
    println!("{name} min/median/MAD ns: {:.2}/{median:.2}/{:.2}", times[0], dev[N / 2]);
}

fn main() {
    let control = Region::new(ALLOC);
    drop(black_box(vec![0u8; 64]));
    let stats = control.change();
    assert!(stats.allocations > 0 && stats.deallocations > 0);
    check::<1>();
    check::<16>();
    check::<64>();
    println!("reset allocations/reallocations/deallocations: 0/0/0 for N=1,16,64");
    let mut stereo = [0.; 16];
    stereo[..2].fill(1.);
    let mut surround = stereo;
    surround[2..6].copy_from_slice(&[1., 0., 1.41, 1.41]);
    let mut meter = Integrated::new(48_000, stereo).unwrap();
    let mut single = [0.; 101];
    let mut hot = [0.; 101];
    for trial in 0..102 {
        for _ in 0..24_137 {
            meter.push(black_box(&[0.25; 16]));
        }
        assert_eq!(meter.gated_blocks(), 2);
        let next = black_box([surround, stereo][trial % 2]);
        let t = Instant::now();
        assert!(black_box(&mut meter).reset_with_weights(next));
        black_box(&meter);
        let elapsed = t.elapsed().as_secs_f64();
        assert_eq!(meter.gated_blocks(), 0);
        let t = Instant::now();
        for _ in 0..512 {
            for weights in [stereo, surround] {
                assert!(black_box(&mut meter).reset_with_weights(black_box(weights)));
                black_box(&meter);
            }
        }
        let batch = t.elapsed().as_secs_f64();
        if trial > 0 {
            single[trial - 1] = elapsed * 1e9;
            hot[trial - 1] = batch * 1e9 / 1024.;
        }
        // Restore the expected starting layout for the next populated measurement.
        assert!(meter.reset_with_weights(next));
    }
    report("16 lanes populated", single);
    report("16 lanes repeated", hot);
}
