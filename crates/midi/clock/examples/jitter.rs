//! Bulk replay for the offline study in followup.py.
//! Input is a little-endian array of fixed-point noise, never a device capture.
use std::io::{self, Read, Write};
use transit_midi_clock::{
    Settings, Trigger,
    source::{Input, Source},
    wire::Message,
};

#[path = "study/grid.rs"]
mod grid;
const N: usize = 768;
const INDEX: [usize; 6] = [2, 3, 5, 12, 24, 48];

fn study(draws: &[i64], bpm: u64, us: u64, single: bool, trigger: Option<Trigger>) -> String {
    let mut s = Source::new(1, Settings::new(12, 1_250_000, trigger).unwrap());
    s.ingest(1, 1, 0, Input::Control { message: Message::Start, watermark: Some(0) }).unwrap();
    let mut unavailable = 0;
    let mut longest = 0;
    let mut streak = 0;
    let mut above = 0;
    let mut first = 0;
    let mut previous = 0;
    let mut errors = [None; 6];
    for (i, &draw) in draws.iter().enumerate() {
        let now = grid::time(i, draw, bpm, us, previous, single);
        previous = now;
        let serial = i as u64 + 1;
        s.ingest(1, serial + 1, now, Input::Clock { serial, stamp_ns: now }).unwrap();
        if let Some(p) = s.cadence().period(now) {
            let den = 2_500_000_000 * u128::from(p.q);
            let delta = (p.p * u128::from(bpm)).abs_diff(den);
            above += usize::from(delta * 100 > den);
            if first == 0 {
                first = i + 1;
            }
            streak = 0;
            if let Some(k) = INDEX.iter().position(|&x| x == i + 1) {
                // Nearest whole ppb, half up.
                errors[k] = Some((delta * 1_000_000_000 + den / 2) / den);
            }
        } else {
            unavailable += 1;
            streak += 1;
            longest = longest.max(streak);
        }
    }
    let readings = errors.map(|e| e.map_or_else(|| "-".into(), |v| v.to_string())).join(",");
    format!("{unavailable},{longest},{above},{first},{readings}")
}

fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::BufWriter::new(io::stdout().lock());
    let trigger = Trigger { residual_ns: 3_000_000, fraction: 16384, growth: 16384, consistency: 16384 };
    for distribution in ["uniform", "gaussian"] {
        for seed in 0..500 {
            let mut block = [0; N * 8];
            input.read_exact(&mut block)?;
            let mut draws = [0; N];
            for (item, raw) in draws.iter_mut().zip(block.as_chunks::<8>().0) {
                *item = i64::from_le_bytes(*raw);
                if item.unsigned_abs() > 16_000_000_000 {
                    return Err(io::Error::other("invalid normalized draw"));
                }
            }
            for bpm in [30, 60, 120, 174, 300] {
                for us in [100, 500, 1000, 2000, 5000] {
                    for (name, t) in [("line", None), ("trigger", Some(trigger))] {
                        for (prefix, single) in [("", false), ("delivery-", true)] {
                            let row = study(&draws, bpm, us, single, t);
                            writeln!(output, "{name},{bpm},{prefix}{distribution},{us},{seed},{row}")?;
                        }
                    }
                }
            }
        }
    }
    if input.read(&mut [0])? != 0 {
        return Err(io::Error::other("trailing draws"));
    }
    output.flush()
}
