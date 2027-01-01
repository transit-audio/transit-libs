//! Native cost of validating and rewriting a million ordered events.
use std::{hint::black_box, time::Instant};
use transit_midi_file::{File, Limits};

fn measure(label: &str, mut op: impl FnMut() -> usize) {
    let expected = op();
    let mut samples = [0.; 11];
    for sample in &mut samples {
        let start = Instant::now();
        assert_eq!(black_box(op()), expected);
        *sample = start.elapsed().as_secs_f64() * 1000.;
    }
    samples.sort_by(f64::total_cmp);
    let median = samples[5];
    let mut dev = samples.map(|v| (v - median).abs());
    dev.sort_by(f64::total_cmp);
    println!("{label} min={:.3} median={:.3} MAD={:.3} ms", samples[0], median, dev[5]);
}
fn main() {
    const N: usize = 1_000_000;
    let mut data = b"MThd\0\0\0\x06\0\0\0\x01\x03\xc0MTrk".to_vec();
    data.extend_from_slice(&((2 * (N - 1) + 5) as u32).to_be_bytes());
    for i in 0..N - 1 {
        data.push(1);
        if i == 0 {
            data.push(0xd0);
        }
        data.push((i % 128) as u8);
    }
    data.extend_from_slice(&[0, 255, 47, 0]);
    let limits = Limits { events: N, ..Limits::UNLIMITED };
    let file = File::parse(&data, limits).unwrap();
    assert_eq!(file.event_count(), N);
    let mut out = vec![0; data.len()];
    println!("{} {} bytes={} events={N}", std::env::consts::OS, std::env::consts::ARCH, data.len());
    measure("validate", || File::parse(black_box(&data), limits).unwrap().event_count());
    measure("visit", || file.tracks().flat_map(|t| t.events()).map(|e| black_box(e).delta as usize).sum());
    measure("write including preflight", || file.write(limits, black_box(&mut out)).unwrap());
    assert_eq!(out, data);
}
