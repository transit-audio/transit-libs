#![forbid(unsafe_code)]
use std::{hint::black_box, time::Instant};
use transit_realtime_publish::Snapshot;

fn report(n: usize, op: &str, mut run: impl FnMut()) {
    let mut timings = [0u128; 1025];
    for batch in &mut timings {
        let t = Instant::now();
        for _ in 0..512 {
            run();
        }
        *batch = t.elapsed().as_nanos();
    }
    timings.sort_unstable();
    println!(
        "{n} {op} batch ns/op min median p99 max {:.2} {:.2} {:.2} {:.2}",
        timings[0] as f64 / 512.,
        timings[512] as f64 / 512.,
        timings[1014] as f64 / 512.,
        timings[1024] as f64 / 512.
    );
}

fn measure<const N: usize>() {
    let s = Snapshot::<N>::new().unwrap();
    let mut w = Snapshot::writer(&s).unwrap();
    report(N, "publish", || {
        black_box(w.publish(black_box(&[42; N])).unwrap());
    });
    for attempts in [1, 2, 16] {
        report(N, &format!("idle-{attempts}"), || {
            black_box(s.read(attempts).unwrap());
        });
    }
    use std::sync::atomic::{AtomicBool, Ordering};
    let stop = AtomicBool::new(false);
    let gate = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            gate.wait();
            while !stop.load(Ordering::Relaxed) {
                w.publish(&[7; N]).unwrap();
            }
        });
        gate.wait();
        for attempts in [1, 2, 16] {
            let mut misses = 0;
            report(N, &format!("concurrent-{attempts}"), || {
                let result = black_box(s.read(attempts).unwrap());
                misses += usize::from(matches!(result, transit_realtime_publish::Read::Contended));
            });
            println!("{N} attempts={attempts} contended={misses}/524800");
        }
        stop.store(true, Ordering::Relaxed);
    });
}

fn main() {
    measure::<2>();
    measure::<12>();
    measure::<19>();
}
