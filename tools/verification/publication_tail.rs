//! Single-operation tails. Time includes two clock reads. No subtraction.
#![forbid(unsafe_code)]
use std::{
    hint::black_box,
    sync::atomic::{AtomicBool, AtomicU64 as Word, Ordering},
    time::Instant,
};

#[allow(dead_code)]
mod protocol {
    include!("../../crates/realtime/publish/src/protocol.rs");

    // Construct the memory image of a writer suspended at an odd
    // sequence. No access hook on the measured read path.
    pub fn stalled<const N: usize>() -> Snapshot<N> {
        let s = Snapshot::new().unwrap();
        s.sequence.store(1, SeqCst);
        s
    }
}
use protocol::{Read, Snapshot};

fn tails(name: &str, mut action: impl FnMut() -> bool) {
    let mut data = vec![0; 100_000];
    let mut missed = 0;
    for elapsed in &mut data {
        let now = Instant::now();
        let unavailable = black_box(action());
        *elapsed = now.elapsed().as_nanos();
        missed += usize::from(unavailable);
    }
    data.sort_unstable();
    println!(
        "{name} ns min median p99 p99.9 max {} {} {} {} {} contended={missed}/100000",
        data[0], data[49999], data[98999], data[99899], data[99999]
    );
}
fn measure<const N: usize>() {
    let s = Snapshot::<N>::new().unwrap();
    let mut w = Snapshot::writer(&s).unwrap();
    tails(&format!("publish-{N}"), || {
        black_box(w.publish(black_box(&[3; N])).unwrap());
        false
    });
    if N == 2 {
        return;
    }
    let stall = protocol::stalled::<N>();
    let read = |slot: &Snapshot<N>, tries| matches!(black_box(slot.read(black_box(tries)).unwrap()), Read::Contended);
    for tries in [1, 2, 16] {
        tails(&format!("idle-{N}-{tries}"), || read(&s, tries));
        tails(&format!("stalled-{N}-{tries}"), || read(&stall, tries));
    }
    let stop = AtomicBool::new(false);
    let gate = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            gate.wait();
            while !stop.load(Ordering::Relaxed) {
                w.publish(&[1; N]).unwrap();
            }
        });
        gate.wait();
        for tries in [1, 2, 16] {
            tails(&format!("continuous-{N}-{tries}"), || read(&s, tries));
        }
        stop.store(true, Ordering::Relaxed);
    });
}
fn main() {
    tails("empty", || false);
    measure::<2>();
    measure::<12>();
    measure::<19>();
}
