//! Compare the same consumer against three separately compiled libraries.
#![forbid(unsafe_code)]
use candidate::{Read, Snapshot};
use std::{
    hint::{black_box, spin_loop},
    sync::{
        Barrier,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

fn summary(label: &str, times: &mut [u64], batch: u64) {
    times.sort_unstable();
    let q = |p: usize| times[(times.len() - 1) * p / 1000] as f64 / batch as f64;
    println!(
        "order {label} samples={} batch={batch} ns min={:.2} median={:.2} p99={:.2} p999={:.2} max={:.2}",
        times.len(),
        q(0),
        q(500),
        q(990),
        q(999),
        q(1000)
    );
}

fn idle(label: &str, mut operation: impl FnMut()) {
    let mut samples = vec![0; 1025];
    for t in &mut samples {
        let begin = Instant::now();
        for _ in 0..512 {
            operation();
        }
        *t = begin.elapsed().as_nanos() as u64;
    }
    summary(label, &mut samples, 512);
}

#[inline(never)]
pub fn publish(w: &mut candidate::Writer<12, &Snapshot<12>>, words: &[u64; 12]) -> u64 {
    w.publish(words).unwrap()
}

fn concurrent(paced: bool) {
    let slot = Snapshot::<12>::new().unwrap();
    let mut writer = Snapshot::writer(&slot).unwrap();
    publish(&mut writer, &[1; 12]);
    let gate = Barrier::new(2);
    let stop = AtomicBool::new(false);
    let mode = if paced { "paced" } else { "saturated" };
    std::thread::scope(|scope| {
        let handle = scope.spawn(|| {
            let mut next = 2;
            let mut costs = Vec::with_capacity(100_000);
            let mut late = 0;
            gate.wait();
            let start = Instant::now();
            while !stop.load(Ordering::Relaxed) {
                if paced {
                    // 24 MIDI pulses per quarter at 300 BPM. Skip missed
                    // deadlines rather than emitting a catch-up burst.
                    let due = start + Duration::from_nanos((next - 1 + late) * 1_000_000_000 / 120);
                    // Host timer coalescing can exceed the pulse interval.
                    // Reserve a polling thread solely for this experiment.
                    while Instant::now() < due {
                        spin_loop();
                    }
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    late = late.max((start.elapsed().as_nanos() as u64 * 120 / 1_000_000_000).saturating_sub(next - 1));
                }
                let words = [next; 12];
                if (paced || next % 128 == 0) && costs.len() < 100_000 {
                    let t = Instant::now();
                    let seq = publish(&mut writer, &words);
                    costs.push(t.elapsed().as_nanos() as u64);
                    assert_eq!(seq, 2 * next);
                } else {
                    assert_eq!(publish(&mut writer, &words), 2 * next);
                }
                next += 1;
            }
            (next - 2, late, costs)
        });
        let mut calls = [0u64; 3];
        let mut misses = [0u64; 3];
        let mut costs: [Vec<u64>; 3] = std::array::from_fn(|_| Vec::with_capacity(100_000));
        let attempts = [1, 2, 16];
        gate.wait();
        let start = Instant::now();
        let duration = Duration::from_millis(if paced { 2500 } else { 750 });
        let mut prior = 0;
        while start.elapsed() < duration {
            for _ in 0..64 {
                for (i, &n) in attempts.iter().enumerate() {
                    let timed = calls[i] % 64 == 0 && costs[i].len() < 100_000;
                    let stamp = timed.then(Instant::now);
                    let result = black_box(slot.read(n)).unwrap();
                    if let Some(t) = stamp {
                        costs[i].push(t.elapsed().as_nanos() as u64);
                    }
                    calls[i] += 1;
                    match result {
                        Read::Value(words, seq) => {
                            assert!(seq >= prior && seq % 2 == 0);
                            assert_eq!(words, [seq / 2; 12]);
                            prior = seq;
                        }
                        Read::Contended => misses[i] += 1,
                        Read::Empty(_) => panic!("no empty publication"),
                    }
                }
            }
        }
        stop.store(true, Ordering::Relaxed);
        let elapsed = start.elapsed();
        let (published, skipped, mut puts) = handle.join().unwrap();
        println!("order {mode} duration={elapsed:?} publishes={published} skipped={skipped}");
        assert!(published > 0 && !puts.is_empty());
        summary(&format!("{mode}-write"), &mut puts, 1);
        for (i, n) in attempts.iter().enumerate() {
            summary(&format!("{mode}-read-{n} refused={}/{}", misses[i], calls[i]), &mut costs[i], 1);
        }
    });
}

fn main() {
    let s = Snapshot::<12>::new().unwrap();
    let mut w = Snapshot::writer(&s).unwrap();
    idle("idle-write", || {
        black_box(publish(&mut w, black_box(&[7; 12])));
    });
    idle("idle-read", || {
        black_box(s.read(1).unwrap());
    });
    idle("hint", spin_loop);
    concurrent(true);
    concurrent(false);
}
