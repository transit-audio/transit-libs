//! In-memory release measurements. Each timed interval includes the step loop.
use super::*;
use std::time::Instant;
use transit_audio_file_flac::{Budget, Cost, Cursor, Point, Source, Step, Workspace, count, verify};

const BLOCK: usize = 4096;
const TOTAL: usize = 16 * BLOCK;
const REV: u64 = 91;
const CAP: Budget = Budget { requests: 256, bytes: 1 << 23, work: 1 << 27, candidates: 256 };

fn stream(rate: u32, depth: u8) -> (Source, Vec<u8>, [Vec<i32>; 2]) {
    let mut file = info(4096, 4096, 2, depth, rate, TOTAL as u64);
    // Independent checksums of the synthetic signed, interleaved LE words.
    // Both rates carry the same codes. Verification includes digest work.
    file[26..42].copy_from_slice(&match depth {
        16 => [155, 111, 230, 45, 192, 38, 60, 249, 150, 119, 210, 126, 103, 113, 54, 5],
        24 => [101, 155, 217, 22, 221, 187, 252, 82, 233, 61, 239, 108, 73, 71, 181, 47],
        _ => unreachable!(),
    });
    let words: [Vec<i32>; 2] = std::array::from_fn(|ch| {
        (0..TOTAL)
            .map(|i| {
                let linear = i as i64 * [12011, 53327][ch] + ch as i64 * 739;
                (linear % (1 << depth) - (1 << (depth - 1))) as i32
            })
            .collect()
    });
    for n in 0..16 {
        let mut bits = Bits::default();
        for plane in &words {
            bits.sub(1, 0);
            for &word in &plane[n * BLOCK..(n + 1) * BLOCK] {
                bits.put(depth.into(), word.into());
            }
        }
        file.extend(seal(vec![255, 248, 192, 16, n as u8], &bits));
    }
    let src = Source {
        info: prefix42(&file).unwrap(),
        audio: 42,
        extent: file.len() as u64,
        revision: REV,
        limits: Limits { frame_bytes: BLOCK * 2 * usize::from(depth / 8) + 128, ..LIMIT },
    };
    (src, file, words)
}

macro_rules! complete {
    ($op:ident,$file:ident) => {{
        let mut response = None;
        loop {
            match $op.step(REV, response).unwrap() {
                Step::Done(value) => break value,
                Step::Read { offset, len } => {
                    let start = offset as usize;
                    response = Some(&$file[start..start + len]);
                }
            }
        }
    }};
}

fn summarize(label: &str, src: Source, size: usize, runs: &[(u128, Cost)]) {
    let mut times: Vec<_> = runs.iter().map(|r| r.0).collect();
    times.sort_unstable();
    let median = (times[7] + times[8]) as f64 / 2.;
    let mut deviations: Vec<_> = times.iter().map(|&t| (t as f64 - median).abs()).collect();
    deviations.sort_by(f64::total_cmp);
    let mad = (deviations[7] + deviations[8]) / 2.;
    let range = |field: fn(Cost) -> u64| {
        let mut values: Vec<_> = runs.iter().map(|r| field(r.1)).collect();
        values.sort_unstable();
        (values[0], (values[7] + values[8]) as f64 / 2., values[15])
    };
    let speed = size as f64 * 1e9 / (median * f64::from(src.info.rate()));
    println!(
        "{}Hz {}bit stereo {label} size={size} n=16 ns min={} median={median} p95={} max={} MAD={mad} median_realtime={speed:.2}x (min,median,max) requests={:?} bytes={:?} frames={:?}",
        src.info.rate(),
        src.info.bits(),
        times[0],
        times[15],
        times[15],
        range(|c| c.requests),
        range(|c| c.bytes),
        range(|c| c.frames)
    );
}

#[test]
#[ignore = "release timing over synthetic in-memory stereo streams"]
fn refill_cost() {
    for (rate, depth) in [(48000, 16), (48000, 24), (192000, 16), (192000, 24)] {
        let (src, file, expected) = stream(rate, depth);
        let mut scratch = vec![0; 2 * BLOCK];
        let mut decoded = vec![0; 2 * BLOCK];
        let mut packed = vec![0; BLOCK * 6];
        macro_rules! memory {
            () => {
                Workspace { scratch: &mut scratch, decoded: &mut decoded, packed: &mut packed }
            };
        }
        let mut runs = Vec::with_capacity(16);
        for checking in [false, true] {
            runs.clear();
            let mut slots = [Point::default(); 16];
            for _ in 0..16 {
                let start = Instant::now();
                let (samples, cost) = if checking {
                    let mut op = verify(src, None, &mut slots, 1, memory!(), CAP).unwrap();
                    let report = complete!(op, file);
                    (report.samples, op.cost())
                } else {
                    let mut op = count(src, memory!(), CAP).unwrap();
                    let total = complete!(op, file);
                    (total, op.cost())
                };
                let elapsed = start.elapsed().as_nanos();
                assert_eq!(samples, TOTAL as u64);
                runs.push((elapsed, cost));
            }
            summarize(if checking { "verify" } else { "count" }, src, TOTAL, &runs);
        }
        let mut points = [Point::default(); 16];
        let mut prep_math = vec![0; 2 * BLOCK];
        let mut prep_audio = vec![0; 2 * BLOCK];
        let mut prep_pack = vec![0; BLOCK * 6];
        let prep = Workspace { scratch: &mut prep_math, decoded: &mut prep_audio, packed: &mut prep_pack };
        let mut op = verify(src, None, &mut points, 1, prep, CAP).unwrap();
        let index = complete!(op, file).index;
        assert_eq!(index.points().len(), 16);
        for (size, indexed) in [(BLOCK, true), (TOTAL, true), (BLOCK, false)] {
            let mut suffixes = vec![vec![0; 2 * BLOCK]; 8];
            let mut cursors: Vec<_> = suffixes.iter_mut().map(|s| Cursor::new(src, s).unwrap()).collect();
            let mut left = vec![GUARD; size];
            let mut right = vec![GUARD; size];
            let mut stage = vec![0; 2 * size];
            runs.clear();
            for i in 0..16 {
                let lane = i % 8;
                let first = if !indexed {
                    (i * 7 % 16) * BLOCK
                } else if size == TOTAL {
                    0
                } else {
                    (lane + i / 8) * BLOCK
                };
                let target = if indexed && size == BLOCK && i >= 8 { None } else { Some(first as u64) };
                left.fill(GUARD);
                right.fill(GUARD);
                let mut planes = [left.as_mut_slice(), right.as_mut_slice()];
                let start = Instant::now();
                let mut op = cursors[lane].read(target, indexed.then_some(index), &mut planes, &mut stage, memory!(), CAP).unwrap();
                let landing = complete!(op, file);
                let elapsed = start.elapsed().as_nanos();
                runs.push((elapsed, op.cost()));
                assert_eq!((landing.first, landing.samples), (first as u64, size));
                assert_eq!(left, expected[0][first..first + size]);
                assert_eq!(right, expected[1][first..first + size]);
            }
            summarize(
                if !indexed {
                    "unindexed-seek"
                } else if size == TOTAL {
                    "indexed-full"
                } else {
                    "indexed-then-forward"
                },
                src,
                size,
                &runs,
            );
        }
    }
}
