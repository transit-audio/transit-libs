//! Batch timings only. No timing assertions.
use std::hint::black_box;
use std::time::Instant;
use transit_time_timecode::Rate;

fn batch(rate: Rate) -> f64 {
    const COUNT: i64 = 1_000_000;
    let start = Instant::now();
    for i in 0..COUNT {
        let sample = black_box((i - COUNT / 2) * 1_601);
        let frame = rate.frame_at(sample, 48_000).unwrap();
        let label = black_box(rate.label(frame));
        let decoded = rate.frame_number(label).unwrap();
        black_box(rate.first_sample(decoded, 48_000).unwrap());
    }
    start.elapsed().as_secs_f64() * 1e9 / COUNT as f64
}

fn main() {
    for rate in [Rate::Fps24, Rate::Fps29_97Drop, Rate::Fps59_94Drop] {
        batch(rate);
        let mut times = [0.0; 7];
        for time in &mut times {
            *time = batch(rate);
        }
        times.sort_by(f64::total_cmp);
        let median = times[3];
        let mut deviations = times.map(|t| (t - median).abs());
        deviations.sort_by(f64::total_cmp);
        println!("{rate:?} ns/round trip   min {:.2}   median {median:.2}   MAD {:.2}", times[0], deviations[3]);
    }
}
