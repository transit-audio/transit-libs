//! Paired stereo timings for the clip budget in ADR 0056, decision 8.8.
//! Run with cargo run --release -p transit-audio-resample --example reader_bench.
//! Add `-- --interleaved` to measure dynamic channel indexing instead.
//! This models a caller with linear fades and an existing mix bus.
use std::hint::black_box;
use std::time::Instant;

use transit_audio_resample::{Frames, Interleaved, SincTable, read_frame};

const RATE: usize = 48_000;
const RUNS: usize = 5;

fn noise(n: usize) -> Vec<f32> {
    let mut s: u32 = 0x1234_5678;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((s >> 8) as f32) / (1u32 << 23) as f32 - 1.0
        })
        .collect()
}

const FADE: usize = RATE / 10;
const GAIN: f32 = 0.75;

fn render<const MIX: bool>(table: &SincTable<'_>, src: &(impl Frames + ?Sized), q: f64, bus: &mut [[f32; 2]]) {
    for (n, dst) in bus.iter_mut().enumerate() {
        let mut frame = [0.0; 2];
        let x = 1_024.25 + n as f64 * q;
        read_frame(table, src, black_box(x), black_box(q), &mut frame);
        if MIX {
            let edge = n.min(RATE - 1 - n);
            let fade = edge.min(FADE) as f32 / FADE as f32;
            let level = GAIN * fade;
            dst[0] += frame[0] * level;
            dst[1] += frame[1] * level;
        } else {
            *dst = frame;
        }
    }
}

fn time<const MIX: bool>(table: &SincTable<'_>, src: &(impl Frames + ?Sized), q: f64, initial: &[[f32; 2]], bus: &mut [[f32; 2]]) -> f64 {
    bus.copy_from_slice(initial);
    let start = Instant::now();
    render::<MIX>(table, src, q, bus);
    black_box(bus);
    start.elapsed().as_secs_f64() * 1e9 / RATE as f64
}

fn main() {
    let mut values = [0.; transit_audio_resample::TABLE_LEN];
    let mut deltas = [0.; transit_audio_resample::TABLE_LEN];
    let table = &SincTable::prepare(&mut values, &mut deltas);
    let data = noise(2 * (32 * RATE + 2_048));
    if std::env::args().any(|arg| arg == "--interleaved") {
        println!("Interleaved");
        bench(table, &Interleaved::new(&data, 2));
    } else {
        println!("Stereo pairs");
        bench(table, data.as_chunks::<2>().0);
    }
}

fn bench(table: &SincTable<'_>, src: &(impl Frames + ?Sized)) {
    let initial = vec![[0.125, -0.25]; RATE];
    let mut read = initial.clone();
    let mut mix = initial.clone();
    println!("Stereo, {RATE} Hz, median of {RUNS} pairs, ns/output frame");
    println!("     rate      read      clip    budget    margin");
    for q in [0.5, 48_000.0 / 44_100.0, 1.059_463_094_359_295_3, 1.5, 1.95, 2.0, 2.01, 3.95, 4.0, 4.01, 8.707_482_993_197_28, 16.47, 31.99, 32.0] {
        // Warm both paths and verify both channels outside the timed region.
        mix.copy_from_slice(&initial);
        render::<false>(table, src, q, &mut read);
        render::<true>(table, src, q, &mut mix);
        for n in 0..RATE {
            let fade = (n as f32 / FADE as f32).min(1.0).min((RATE - 1 - n) as f32 / FADE as f32);
            for ch in 0..2 {
                let expected = initial[n][ch] + read[n][ch] * (GAIN * fade);
                assert_eq!(mix[n][ch].to_bits(), expected.to_bits(), "q={q} frame={n} ch={ch}");
            }
        }
        let mut reads = [0.; RUNS];
        let mut clips = [0.; RUNS];
        for i in 0..RUNS {
            if i % 2 == 0 {
                reads[i] = time::<false>(table, src, q, &initial, &mut read);
                clips[i] = time::<true>(table, src, q, &initial, &mut mix);
            } else {
                clips[i] = time::<true>(table, src, q, &initial, &mut mix);
                reads[i] = time::<false>(table, src, q, &initial, &mut read);
            }
        }
        reads.sort_by(f64::total_cmp);
        clips.sort_by(f64::total_cmp);
        let budget = (q / 2.0).max(1.0) * 1e7 / RATE as f64;
        let clip = clips[RUNS / 2];
        println!("{q:9.4} {:9.1} {clip:9.1} {budget:9.1} {:+9.1}", reads[RUNS / 2], budget - clip);
    }
}
