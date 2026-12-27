//! Cost of storing blocks and finishing a programme, excluding filtering and I/O.
//! Use release builds. A timing is evidence for this host, never a pass threshold.
use std::{hint::black_box, time::Instant};
use transit_audio_loudness::{ExactIntegrated, Integrated, required_blocks};

fn measure(hz: u32, seconds: u64, expected: u32) {
    let frames = seconds * u64::from(hz);
    let count = usize::try_from(required_blocks(hz, frames).unwrap()).unwrap();
    let mut storage = vec![0.; count];
    let mut fill = [0_u128; 5];
    let mut scan = fill;
    for run in 0..=5 {
        let mut m = ExactIntegrated::new(hz, [1., 1.], &mut storage).unwrap();
        let start = Instant::now();
        for step in 0..seconds * 10 {
            let x = ((step * 17) % 1_024) as f32 / 1_024.;
            for _ in 0..hz / 10 {
                m.push(black_box(&[x, x])).unwrap();
            }
        }
        let ingest = start.elapsed().as_nanos();
        let start = Instant::now();
        let value = black_box(m.finish()).unwrap().unwrap().to_bits();
        let finish = start.elapsed().as_nanos();
        if run > 0 {
            assert_eq!(expected, value);
            fill[run - 1] = ingest;
            scan[run - 1] = finish;
        }
    }
    fill.sort_unstable();
    scan.sort_unstable();
    println!(
        "hz={hz} seconds={seconds} frames={frames} bytes={} result={:08x} ingest_ns={fill:?} finish_ns={scan:?}",
        size_of_val(&storage[..]),
        expected
    );
}

fn main() {
    println!("stereo exact={} live={} live16={}", size_of::<ExactIntegrated<2>>(), size_of::<Integrated<2>>(), size_of::<Integrated<16>>());
    // Independent integer calculation: each stereo block is the sum of
    // four squared step numerators divided by 2^21. Compare 10*N times
    // each numerator to their total, then convert the surviving means
    // (249, 30_334 and 728_150 blocks respectively) to binary32 LUFS.
    measure(48_000, 30, 0xbfe6_794d);
    // Use the minimum rate for long histories. This tests the same
    // number of gate decisions without rendering a day's 48 kHz stream.
    measure(1_000, 3_600, 0xbfdf_4367);
    measure(1_000, 86_400, 0xbfdf_023b);
}
