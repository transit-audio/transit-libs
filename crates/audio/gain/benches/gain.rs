use std::{hint::black_box, time::Instant};
use transit_audio_gain::{db_to_gain, db_to_gain_f64, db_to_gain_f64_unrounded, gain_to_db, pan_gains};

fn measure<T: Copy, U>(name: &str, inputs: &[T], convert: impl Fn(T) -> U) {
    const PASSES: usize = 128;
    let sample = || {
        let start = Instant::now();
        for _ in 0..PASSES {
            for &value in inputs {
                black_box(convert(black_box(value)));
            }
        }
        start.elapsed().as_secs_f64() * 1e9 / (PASSES * inputs.len()) as f64
    };
    sample();
    let mut timings = [0.0; 31];
    timings.fill_with(sample);
    timings.sort_unstable_by(f64::total_cmp);
    let min = timings[0];
    let median = timings[timings.len() / 2];
    let mut deviations = timings.map(|t| (t - median).abs());
    deviations.sort_unstable_by(f64::total_cmp);
    let mad = deviations[deviations.len() / 2];
    println!("{name:28} min {min:7.2}  median {median:7.2}  MAD {mad:6.2} ns/call");
}

fn main() {
    let levels: [f64; 720] = std::array::from_fn(|i| (i as f64 - 600.0) / 10.0);
    let db = levels.map(|d| d as f32);
    let amplitudes = db.map(db_to_gain);
    let positions: [f32; 199] = std::array::from_fn(|i| (i as f32 - 99.0) / 100.0);
    measure("db_to_gain", &db, db_to_gain);
    measure("db_to_gain_f64", &levels, |d| db_to_gain_f64(d, 12.0));
    measure("db_to_gain_f64_unrounded", &levels, |d| db_to_gain_f64_unrounded(d, 12.0));
    measure("gain_to_db", &amplitudes, gain_to_db);
    for law in [0.0, -3.0, -4.5, -6.0] {
        measure(&format!("pan_gains ({law} dB)"), &positions, |p| pan_gains(p, law));
    }
}
