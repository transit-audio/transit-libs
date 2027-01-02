//! Noisy step response. Standard input uses the same signed draws as jitter.rs.
use std::io::{self, Read, Write};
use transit_midi_clock::{
    Settings, Trigger,
    source::{Input, Source},
    wire::Message,
};
#[path = "study/grid.rs"]
mod grid;

const CHANGE: usize = 96;
const END: usize = 768;

#[derive(Default)]
struct ResultRow {
    missing: usize,
    bad1: usize,
    bad5: usize,
    half: usize,
    settle: usize,
    missing24: usize,
    bad24: usize,
    bad5_24: usize,
    early_fade: bool,
}

fn replay(draws: &[u8], us: u64, pct: i32, settings: Settings) -> ResultRow {
    let mut source = Source::new(1, settings);
    source.ingest(1, 1, 0, Input::Control { message: Message::Start, watermark: Some(0) }).unwrap();
    // Use five times the rate and five times the index to represent 118.8 and 121.2 exactly.
    let target = (6 * (100 + pct)) as u64;
    let mut row = ResultRow::default();
    let mut prior = 0;
    let mut good = 0;
    for (i, bytes) in draws.as_chunks::<8>().0.iter().enumerate() {
        let draw = i64::from_le_bytes(*bytes);
        assert!(draw.unsigned_abs() <= 16_000_000_000);
        let stamp = if i <= CHANGE {
            grid::time(i, draw, 120, us, prior, false)
        } else {
            // The first 96 intervals span exactly two seconds.
            (2_000_000_000 + grid::time((i - CHANGE) * 5, draw, target, us, 0, false)).max(prior)
        };
        prior = stamp;
        let serial = i as u64 + 1;
        let change = source.ingest(1, serial + 1, stamp, Input::Clock { serial, stamp_ns: stamp }).unwrap();
        assert!(change.prior_stall.is_none());
        if i <= CHANGE {
            continue;
        }
        let clock = i - CHANGE;
        let Some(period) = source.cadence().period(stamp) else {
            good = 0;
            row.missing += 1;
            row.missing24 += usize::from(clock <= 24);
            continue;
        };
        let tempo = 12_500_000_000 * u128::from(period.q);
        let ideal = u128::from(target) * period.p;
        let halfway = (ideal + 600 * period.p) / 2;
        let reached = if pct > 0 { tempo >= halfway } else { tempo <= halfway };
        if reached && row.half == 0 {
            row.half = clock;
        }
        if !reached && row.half != 0 && clock <= 24 {
            row.early_fade = true;
        }
        let error = tempo.abs_diff(ideal);
        if 100 * error > ideal {
            good = 0;
            row.bad1 += 1;
            row.bad24 += usize::from(clock <= 24);
        } else {
            good += 1;
            if good == 4 && row.settle == 0 {
                row.settle = clock - 3;
            }
        }
        if 20 * error > ideal {
            row.bad5 += 1;
            row.bad5_24 += usize::from(clock <= 24);
        }
    }
    row
}

fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::BufWriter::new(io::stdout().lock());
    let trigger = Trigger { residual_ns: 3_000_000, fraction: 16384, growth: 16384, consistency: 16384 };
    for kind in ["uniform", "gaussian"] {
        for seed in 0..500 {
            let mut raw = [0; END * 8];
            input.read_exact(&mut raw)?;
            for us in [500, 1000, 2000] {
                for pct in [-20, -5, -1, 1, 5, 20, 100] {
                    for (profile, t) in [("line", None), ("trigger", Some(trigger))] {
                        let r = replay(&raw, us, pct, Settings::new(12, 1_250_000, t).unwrap());
                        writeln!(
                            out,
                            "{kind},{us},{pct},{profile},{seed},{},{},{},{},{},{},{},{},{}",
                            r.missing,
                            r.bad1,
                            r.bad5,
                            r.half,
                            r.settle,
                            r.missing24,
                            r.bad24,
                            r.bad5_24,
                            u8::from(r.early_fade)
                        )?;
                    }
                }
            }
        }
    }
    if input.read(&mut [0])? != 0 {
        return Err(io::Error::other("trailing draws"));
    }
    out.flush()
}
