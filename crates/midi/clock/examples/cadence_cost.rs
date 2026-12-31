//! Separate receipt, observation and render-side advance costs.
use std::{hint::black_box, time::Instant};
use transit_midi_clock::{
    Estimator, Settings, Snapshot, Trigger,
    source::{Change, Input, Source},
};

fn report(op: &str, mut work: impl FnMut()) {
    let mut samples = [0; 101];
    for batch in &mut samples {
        let start = Instant::now();
        for _ in 0..1024 {
            work()
        }
        *batch = start.elapsed().as_nanos();
    }
    samples.sort_unstable();
    println!("{op} ns/op min median p99 max {:?}", [0, 50, 99, 100].map(|i| samples[i] as f64 / 1024.));
}
fn main() {
    println!(
        "bytes estimator={} source={} snapshot={} change={}",
        size_of::<Estimator>(),
        size_of::<Source>(),
        size_of::<Snapshot>(),
        size_of::<Change>()
    );
    let trigger = Trigger { residual_ns: 3_000_000, fraction: 16384, growth: 16384, consistency: 16384 };
    for n in [4, 12, 18, 24] {
        let mut s = Source::new(1, Settings::new(n, 1_250_000, Some(trigger)).unwrap());
        let mut i = 0;
        report(&format!("pulse-{n}"), || {
            i += 1;
            let t = i * 20_000_000;
            black_box(s.ingest(1, i, t, Input::Clock { serial: i, stamp_ns: t }).unwrap());
        });
        let now = i * 20_000_000;
        report(&format!("observe-{n}"), || {
            black_box(black_box(&s).words());
        });
        let words = s.cadence().words();
        report(&format!("read-advance-{n}"), || {
            let v = Snapshot::from_words(black_box(words)).unwrap();
            black_box(v.advance(now, 1, 20_833_333_333).unwrap());
        });
    }
}
