//! Line-oriented replay driver. Input settings, pulses, breaks and pure reads.
use std::io::{self, BufRead};
use transit_midi_clock::{Estimator, Settings, Trigger};

fn main() {
    let events = std::env::args().nth(1).as_deref() == Some("--events");
    let mut clock = None;
    for row in io::stdin().lock().lines().map_while(Result::ok) {
        let values: Vec<u64> = row.split_whitespace().map(|s| s.parse().unwrap()).collect();
        if let [0, width, floor, enabled, r, k, g, c] = values[..] {
            let trigger = (enabled != 0).then_some(Trigger { residual_ns: r as u32, fraction: k as u32, growth: g as u32, consistency: c as u32 });
            clock = Some(Estimator::new(1, Settings::new(width as u8, floor as u32, trigger).unwrap()));
            continue;
        }
        let meter = clock.as_mut().unwrap();
        let [op, i, t, now, d] = values[..] else { panic!("malformed replay line") };
        match op {
            1 => {
                let _ = meter.pulse(1, i, t);
            }
            2 => meter.unknown_loss(1).unwrap(),
            3 => {}
            _ => panic!("unknown operation"),
        }
        let s = meter.snapshot();
        assert_eq!(transit_midi_clock::Snapshot::from_words(s.words()), Some(s));
        let (p, q, stamp) = s.last_admission().map_or((0, 0, 0), |(v, t)| (v.p, v.q, t));
        if events {
            print!("{} ", u8::from(s.events().span_cancelled));
        }
        println!(
            "{} {p} {q} {stamp} {} {} {} {} {} {} {}",
            s.points(),
            s.rollback_count(),
            u8::from(s.period(s.last_arrival().unwrap_or(0)).is_some()),
            u8::from(s.lost(now)),
            u8::from(s.pending_step()),
            s.quarantine_count().unwrap_or(24),
            s.advance(now, 1, d).unwrap_or(0),
            s.bpm(now).map_or(0, f64::to_bits)
        );
    }
}
