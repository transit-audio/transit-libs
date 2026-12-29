use std::{hint::black_box, time::Instant};
use transit_audio_peak::{sample_peak, sample_peak_report};

fn timed(data: &[f32], report: bool) -> f64 {
    let runs = 524_288 / data.len();
    let start = Instant::now();
    if report {
        for _ in 0..runs {
            black_box(sample_peak_report(black_box(data)));
        }
    } else {
        for _ in 0..runs {
            black_box(sample_peak(black_box(data)));
        }
    }
    start.elapsed().as_secs_f64() * 1e9 / runs as f64
}

fn main() {
    println!("samples,mixed,report,min_ns,median_ns,mad_ns");
    for n in [64, 128, 512, 4096] {
        for mixed in [false, true] {
            let x: Vec<_> = (0..n).map(|i| if mixed && i % 4 == 0 { f32::INFINITY } else { (i % 17) as f32 / 16.0 }).collect();
            let mut times = [[0.; 21]; 2];
            for i in 0..22 {
                for j in [i % 2, 1 - i % 2] {
                    let t = timed(&x, j == 1);
                    if i > 0 {
                        times[j][i - 1] = t;
                    }
                }
            }
            for (j, mut values) in times.into_iter().enumerate() {
                values.sort_by(f64::total_cmp);
                let median = values[10];
                let mut delta = values.map(|t| (t - median).abs());
                delta.sort_by(f64::total_cmp);
                println!("{n},{mixed},{j},{:.2},{median:.2},{:.2}", values[0], delta[10]);
            }
        }
    }
}
