//! Real time (ADR 0056, decisions 8.8 and 13.1): reading neither allocates nor runs an unbounded loop.
//! A counting allocator (`stats_alloc`) watches reads at every rate
//! band, the largest rate, refused inputs and the direct path; a counting source checks that one output
//! frame reads at most `2·16·max(1, q) + 1` frames a channel, each once.

mod common;

use std::cell::Cell;

use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use transit_audio_resample::{Frames, Interleaved, MAX_RATE, ReadStatus, SincTable, direct, halo, read_frame, read_frame_with_status, taps};

#[global_allocator]
static ALLOC: &StatsAlloc<std::alloc::System> = &INSTRUMENTED_SYSTEM;

// Run without libtest so only this thread can affect the process-wide counter.
fn main() {
    let control = Region::new(ALLOC);
    drop(std::hint::black_box(vec![0_u8; 64]));
    let stats = control.change();
    assert!(stats.allocations > 0 && stats.deallocations > 0, "inactive allocation probe: {stats:?}");

    reading_does_not_allocate();
    one_frame_reads_a_bounded_ascending_tap_set();
}

fn reading_does_not_allocate() {
    let mut values = [0.; transit_audio_resample::TABLE_LEN];
    let mut deltas = [0.; transit_audio_resample::TABLE_LEN];
    let src = common::noise(5, 2 * 8192);
    let s = Interleaved::new(&src, 2);
    let stereo = src.as_chunks::<2>().0;
    let rates = [1.0 / 32.0, 0.5, 0.918_75, 1.0, 1.088_4, 1.5, 2.0, 2.01, 3.95, 4.0, 16.47, MAX_RATE, 0.0, f64::NAN, 64.0];
    let region = Region::new(ALLOC);
    let sum = {
        let t = &SincTable::prepare(&mut values, &mut deltas);
        let mut out = [0.0f32; 2];
        let mut sum = 0.0f32;
        for &q in &rates {
            for j in 0..64 {
                let x = 4000.0 + f64::from(j) * 0.37;
                read_frame(t, &s, x, q, &mut out);
                sum += out[0] + out[1];
                assert_eq!(read_frame_with_status(t, stereo, x, q, &mut out), ReadStatus::Finite);
                read_frame(t, stereo, x, q, &mut out);
                sum += out[0] + out[1];
                sum += direct(x, q).map_or(0.0, |k| k as f32);
                sum += halo(q) as f32;
            }
        }
        sum
    };
    let stats = region.change();
    assert!(sum.is_finite());
    assert!(stats.allocations == 0 && stats.deallocations == 0 && stats.reallocations == 0, "{stats:?}");
}

/// A stereo source that counts every frame asked of it.
struct Counting {
    calls: Cell<usize>,
    last: Cell<i64>,
}

impl Frames for Counting {
    fn channels(&self) -> usize {
        2
    }

    fn sample(&self, channel: usize, frame: i64) -> f32 {
        assert_eq!(channel, self.calls.get() % 2);
        if channel == 0 {
            assert!(frame > self.last.get(), "frame {frame} asked twice or out of order");
            self.last.set(frame);
        } else {
            assert_eq!(frame, self.last.get());
        }
        self.calls.set(self.calls.get() + 1);
        1.0
    }
}

fn one_frame_reads_a_bounded_ascending_tap_set() {
    let mut values = [0.; transit_audio_resample::TABLE_LEN];
    let mut deltas = [0.; transit_audio_resample::TABLE_LEN];
    let t = &SincTable::prepare(&mut values, &mut deltas);
    for q in [1.0 / 32.0, 0.5, 1.0, 1.000_001, 1.5, 2.0, 2.01, 3.95, 4.0, 16.47, MAX_RATE] {
        let m = q.max(1.0);
        for j in 0..100 {
            let base = if j < 50 { 123.0 } else { 1024.0 };
            let x = base + f64::from(j % 50) * 0.173;
            let src = Counting { calls: Cell::new(0), last: Cell::new(i64::MIN) };
            let mut out = [0.0f32; 2];
            read_frame(t, &src, x, q, &mut out);
            let count = src.calls.replace(0);
            src.last.set(i64::MIN);
            assert_eq!(read_frame_with_status(t, &src, x, q, &mut out), ReadStatus::Finite);
            assert_eq!(count, src.calls.get());
            let per_channel = src.calls.get() / 2;
            assert_eq!(per_channel, taps(x, q).count(), "q = {q}, x = {x}");
            assert!(per_channel as f64 <= 2.0 * 16.0 * m + 1.0, "q = {q}, x = {x}: {per_channel} taps");
        }
    }
}
