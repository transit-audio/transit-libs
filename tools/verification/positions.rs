//! Resident planar stereo. Four independent positions share a tap loop.
#![forbid(unsafe_code)]
use std::{hint::black_box, time::Instant};
use transit_audio_resample::{PHASES, Planar, SincTable, TABLE_LEN, read, read_frame, taps};

type Frame = [f32; 2];
const WIDTH: usize = 4;

#[inline(never)]
fn group(table: &SincTable, src: [&[f32]; 2], pos: [f64; WIDTH], rate: f64) -> [Frame; WIDTH] {
    compute(table, src, pos, rate)
}

#[inline(always)]
fn compute(table: &SincTable, src: [&[f32]; 2], pos: [f64; WIDTH], rate: f64) -> [Frame; WIDTH] {
    let ranges = pos.map(|x| taps(x, rate));
    let start = ranges.each_ref().map(|r| r.start);
    let common = ranges.iter().map(|r| r.end - r.start).min().unwrap();
    let scale = rate.max(1.);
    let mut sums = [[0f32; WIDTH]; 2];
    for j in 0..common {
        let frames = start.map(|k| k + j);
        let coords: [_; WIDTH] = std::array::from_fn(|i| (pos[i] - frames[i] as f64).abs() / scale * PHASES as f64);
        let index = coords.map(|v| v as i32);
        let weights: [_; WIDTH] = std::array::from_fn(|i| {
            let k = index[i] as usize;
            let f = (coords[i] - index[i] as f64) as f32;
            table.values()[k] + f * table.deltas()[k]
        });
        for ch in 0..2 {
            let samples = frames.map(|k| src[ch].get(k as usize).copied().unwrap_or(0.));
            for i in 0..WIDTH {
                sums[ch][i] += samples[i] * weights[i];
            }
        }
    }
    std::array::from_fn(|i| {
        let mut out = sums.map(|s| s[i]);
        for k in start[i] + common..ranges[i].end {
            let w = table.coefficient((pos[i] - k as f64).abs() / scale);
            for ch in 0..2 {
                out[ch] += src[ch].get(k as usize).copied().unwrap_or(0.) * w;
            }
        }
        if rate > 1. {
            out = out.map(|s| s * (1. / rate) as f32);
        }
        out
    })
}
#[inline(never)]
fn render<const MODE: u8>(table: &SincTable, src: [&[f32]; 2], first: i64, offset: i64, rate: f64, output: &mut [Frame]) {
    let position = |j: usize| offset as f64 + (first + j as i64) as f64 * rate;
    let mut i = 0;
    if MODE >= 2 {
        for chunk in output.chunks_exact_mut(WIDTH) {
            let pos = std::array::from_fn(|lane| position(i + lane));
            let result = if MODE == 2 { group(table, src, pos, rate) } else { compute(table, src, pos, rate) };
            chunk.copy_from_slice(&result);
            i += WIDTH;
        }
    }
    for (j, value) in output.iter_mut().enumerate().skip(i) {
        let x = position(j);
        if MODE == 0 {
            *value = src.map(|ch| read(table, ch, x, rate));
        } else {
            read_frame(table, &Planar(&src), x, rate, value);
        }
    }
}
fn main() {
    let mut values = [0.; TABLE_LEN];
    let mut deltas = values;
    let table = SincTable::prepare(&mut values, &mut deltas);
    let samples: Vec<_> = (0..20_000u32).map(|i| i.wrapping_mul(2_654_435_761) as i32 as f32 / 2_147_483_648.).collect();
    let src = [&samples[1..9_990], &samples[10_003..]];
    println!("rate block mono stereo grouped inline (ns/frame min/median/MAD)");
    for rate in [0.919, 1.088, 2., 3.7, 8.] {
        let mut split = [[[0.; 2]; 16]; 4];
        for (run, dst) in [render::<0>, render::<1>, render::<2>, render::<3>].iter().zip(&mut split) {
            run(&table, src, -7, 512, rate, &mut dst[..7]);
            run(&table, src, 0, 512, 1.5, &mut dst[7..]);
        }
        for (mode, dst) in split.iter().enumerate().skip(1) {
            for i in 0..16 {
                for ch in 0..2 {
                    assert_eq!(split[0][i][ch].to_bits(), dst[i][ch].to_bits(), "split rate={rate} mode={mode} output={i} ch={ch}");
                }
            }
        }
        for count in [3, 4, 7, 16, 32, 128, 512] {
            let mut out = [(); 4].map(|_| vec![[0.; 2]; count]);
            let calls = [render::<0>, render::<1>, render::<2>, render::<3>];
            for (first, offset) in [(-9, 0), (1, 0), (13, 512), (-3, 9990), (0, 10_200)].into_iter().chain((14..=19).map(|j| (j, 512))) {
                for (run, dst) in calls.iter().zip(&mut out) {
                    run(&table, src, first, offset, rate, dst);
                }
                for mode in 1..4 {
                    for i in 0..count {
                        for ch in 0..2 {
                            assert_eq!(
                                out[0][i][ch].to_bits(),
                                out[mode][i][ch].to_bits(),
                                "mode={mode} rate={rate} first={first} offset={offset} output={i} ch={ch}"
                            );
                        }
                    }
                }
            }
            if count < 4 {
                continue;
            }
            let mut times = [[0.; 12]; 4];
            let reps = 4096 / count;
            for round in 0..13 {
                for j in 0..4 {
                    let mode = (round + j) % 4;
                    let t = Instant::now();
                    for rep in 0..reps {
                        calls[mode](&table, src, black_box(13 + (rep % 7) as i64), 512, rate, &mut out[mode]);
                        black_box(&out[mode]);
                    }
                    let ns = t.elapsed().as_secs_f64() * 1e9 / (reps * count) as f64;
                    if round > 0 {
                        times[mode][round - 1] = ns;
                    }
                }
            }
            print!("{rate} {count}");
            for mut a in times {
                a.sort_by(f64::total_cmp);
                let median = (a[5] + a[6]) / 2.;
                let mut d = a.map(|x| (x - median).abs());
                d.sort_by(f64::total_cmp);
                print!(" {:.2}/{:.2}/{:.2}", a[0], median, (d[5] + d[6]) / 2.);
            }
            println!();
        }
    }
}
