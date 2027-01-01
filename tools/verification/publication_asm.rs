#![forbid(unsafe_code)]
#![no_std]

use transit_realtime_publish::*;

#[inline(never)]
pub fn snapshot_read(s: &Snapshot<12>) -> Result<Read<12>, InvalidAttempts> {
    s.read(1)
}

#[cfg(detail)]
#[inline(never)]
pub fn snapshot_observe(s: &Snapshot<12>) -> Observation<12> {
    s.observe()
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
