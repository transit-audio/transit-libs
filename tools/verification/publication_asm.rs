#![forbid(unsafe_code)]
#![no_std]

use transit_realtime_publish::*;

// Compile the same assertions against both shipping revisions.
#[cfg(detail)]
const LAYOUT: [(usize, usize); 19] = {
    macro_rules! check {
        ($($n:literal),*) => {[$((size_of::<Snapshot<$n>>(), align_of::<Snapshot<$n>>())),*]};
    }
    check!(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19)
};

#[cfg(detail)]
const _: () = {
    let mut i = 0;
    while i < LAYOUT.len() {
        assert!(LAYOUT[i].0 == (i + 4) * 8 && LAYOUT[i].1 == 8);
        i += 1;
    }
};

#[cfg(test)]
extern crate std;

#[cfg(all(test, detail))]
#[test]
fn snapshot_layout() {
    for (i, (size, alignment)) in LAYOUT.iter().enumerate() {
        std::println!("width={} size={size} align={alignment}", i + 1);
    }
}

#[inline(never)]
pub fn snapshot_read(s: &Snapshot<12>) -> Result<Read<12>, InvalidAttempts> {
    s.read(1)
}

#[cfg(detail)]
#[inline(never)]
pub fn snapshot_observe(s: &Snapshot<12>) -> Observation<12> {
    s.observe()
}

#[cfg(detail)]
#[inline(never)]
pub fn snapshot_pair(s: &Snapshot<2>) -> Observation<2> {
    s.observe()
}

#[cfg(detail)]
#[inline(never)]
pub fn snapshot_retry(s: &Snapshot<12>, attempts: u8) -> Result<Read<12>, InvalidAttempts> {
    s.read(attempts)
}

#[inline(never)]
pub fn snapshot_write(w: &mut Writer<2, &Snapshot<2>>, data: &[u64; 2]) -> Result<u64, Exhausted> {
    w.publish(data)
}

#[inline(never)]
pub fn terminal_claim(w: &mut Producer<3, &Terminal<3>>, g: u64, data: &[u64; 3]) -> bool {
    w.claim(g, data)
}

#[inline(never)]
pub fn terminal_close(w: &mut Owner<3, &Terminal<3>>, g: u64) -> bool {
    w.close(g)
}

#[inline(never)]
pub fn terminal_read(s: &Terminal<3>, g: u64) -> Outcome<3> {
    s.read(g)
}
