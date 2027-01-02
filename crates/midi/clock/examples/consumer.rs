//! Offline adapter for trusted traces. One producer owns timing and transport.
//! Hosts must drain before polling, classify loss, capture marks before queue
//! drops, and decide when to play, smooth, or substitute a provisional tempo.
//! The trace queries at effective receipt, assuming stamps share that timeline.
//! In production convert query times to the stamp domain for cadence reads.

use std::io::{self, BufRead, Write};
use transit_midi_clock::{
    PeriodChoice, Settings, Snapshot, Trigger,
    source::{Input, Loss, Source},
    wire::Message,
};

fn number(field: &str) -> u64 {
    field.parse().unwrap()
}

fn loss(kind: &str) -> Loss {
    match kind {
        "pulses" => Loss::PulsesOnly,
        "transport" => Loss::PossibleTransport,
        _ => panic!("invalid loss"),
    }
}

fn reading(view: Snapshot, now: u64) -> (String, String) {
    let period = view.period_choice(now);
    let support = view.current_support(now);
    assert_eq!(matches!(period, Some(PeriodChoice::Current(_))), support.is_some());
    let choice = match period {
        None => "-".into(),
        Some(PeriodChoice::Current(p)) => format!("{}/{}", p.p, p.q),
        Some(PeriodChoice::Held { period: p, admitted_ns }) => {
            format!("{}/{}@{admitted_ns}", p.p, p.q)
        }
    };
    let evidence = match support {
        None => "-".into(),
        Some(s) => format!("{}/{}/{}", s.intervals, s.window, u8::from(s.bridged)),
    };
    (choice, evidence)
}

// A second consumer gets only the current packet, with no access to the
// producer or earlier inputs. Both endpoints must pin the same revision.
fn subscriber(packet: [u64; 12], now: u64) -> (String, String) {
    let view = Snapshot::from_words(packet).unwrap();
    assert_eq!(view.words(), packet);
    reading(view, now)
}

fn replay(input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut lines = input.lines();
    let header = lines.next().unwrap()?;
    let mut fields = header.split_whitespace();
    let mut generation = number(fields.next().unwrap());
    let trigger = match fields.next().unwrap() {
        "0" => None,
        "1" => Some(Trigger { residual_ns: 3_000_000, fraction: 16_384, growth: 16_384, consistency: 16_384 }),
        _ => panic!("invalid trigger"),
    };
    let settings = Settings::new(12, 1_250_000, trigger).unwrap();
    let mut source = Source::new(generation, settings);
    let mut clocks = 0_u64;
    for line in lines {
        let line = line?;
        let row: Vec<_> = line.split_whitespace().collect();
        let receipt = number(row[0]);
        let now = match row.as_slice() {
            [_, "-", "reopen", next] => {
                generation = number(next);
                source.reopen(generation, receipt).unwrap();
                0
            }
            [_, "-", "poll"] => {
                source.poll(generation, receipt).unwrap();
                receipt
            }
            [_, "-", "cut", ordinal, kind, previous] => {
                // Delivery can be arbitrarily late. Only the producer anchor matters.
                source.ingest_untimed_loss(generation, number(ordinal), number(previous), loss(kind)).unwrap().0
            }
            [_, event, kind, ordinal, value] => {
                let input = match *kind {
                    "clock" => {
                        clocks += 1;
                        Input::Clock { serial: number(value), stamp_ns: if *event == "-" { receipt } else { number(event) } }
                    }
                    "loss" => Input::UnknownLoss(loss(value)),
                    control => Input::Control {
                        message: match control {
                            "start" => Message::Start,
                            "stop" => Message::Stop,
                            "continue" => Message::Continue,
                            _ => panic!("invalid control"),
                        },
                        watermark: Some(number(value)),
                    },
                };
                source.ingest(generation, number(ordinal), receipt, input).unwrap();
                receipt
            }
            _ => panic!("invalid row"),
        };
        let words = source.words();
        let live = source.cadence();
        if row[2] == "clock" && live.future_stamp() {
            // One diagnostic per accepted Clock. Controls can retain the flag.
            eprintln!("source {generation} rejected timing at ordinal {}", row[3]);
            assert_eq!(source.phase_point(), None);
            assert_eq!(live.current_support(now), None);
        }
        let first = reading(live, now);
        let subscribed = if clocks >= 48 {
            assert_eq!(subscriber(live.words(), now), first);
            assert_eq!(source.words(), words);
            assert_eq!(source.cadence().words(), live.words());
            1
        } else {
            0
        };
        write!(output, "{subscribed} ")?;
        for word in words {
            write!(output, "{word} ")?;
        }
        writeln!(output, "{} {}", first.0, first.1)?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    replay(io::stdin().lock(), io::BufWriter::new(io::stdout().lock()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(trace: &str) -> String {
        let mut output = Vec::new();
        replay(trace.as_bytes(), &mut output).unwrap();
        String::from_utf8(output).unwrap()
    }

    #[test]
    fn consumer_checks_for_unusable_timing() {
        let output = run("1 0\n0 0 clock 1 1\n20000000 20000000 clock 2 2\n40000000 40000001 clock 3 3\n");
        let last = output.lines().last().unwrap();
        let packet: Vec<u64> = last.split_whitespace().skip(1).take(12).map(number).collect();
        let view = Snapshot::from_words(packet.try_into().unwrap()).unwrap();
        assert!(view.future_stamp());
        assert_eq!(view.age(19_999_999), Some((0, true)));
        assert_eq!(subscriber(view.words(), 19_999_999), ("-".into(), "-".into()));
        assert_eq!(subscriber(view.words(), 40_000_000), ("20000000/1@20000000".into(), "-".into()));
    }

    #[test]
    fn marked_transport_stamps_and_loss() {
        let trace = "7 0
0 - start 1 0
1000000 0 clock 2 1
22000000 20000000 clock 3 2
23000000 - stop 4 2
24000000 - continue 5 2
40000000 - clock 6 3
41000000 - loss 7 pulses
42000000 - poll
900000000 - cut 8 transport 41000000
950000000 - reopen 8
0 - clock 1 1";
        let output = run(trace);
        let rows: Vec<_> = output.lines().collect();
        assert_eq!(rows.len(), 11);
        assert!(rows.iter().all(|r| r.split_whitespace().count() == 22));
        let fraction = rows[2].split_whitespace().nth(20).unwrap();
        let (p, q) = fraction.split_once('/').unwrap();
        assert_eq!(p.parse::<u128>().unwrap(), 20_000_000 * u128::from(number(q)));
        assert!(rows[2].ends_with(" 1/12/0"));
        assert!(rows[9].ends_with(" - -"));
        assert!(rows[10].ends_with(" - -"));
        assert_eq!(run(&trace.replace("900000000", "43000000")), output);
    }

    #[test]
    fn late_subscriber_observes_expiry_and_reset() {
        let mut trace = String::from("1 1\n");
        for i in 1..=50 {
            trace.push_str(&format!("{} - clock {i} {i}\n", i * 20_000_000));
        }
        trace.push_str("1500000001 - poll\n1600000000 - reopen 2\n");
        let output = run(&trace);
        let rows: Vec<_> = output.lines().collect();
        assert!(rows[46].starts_with("0 "));
        assert!(rows[47..].iter().all(|row| row.starts_with("1 ")));
        assert!(rows[47].ends_with(" 12/12/0"));
        assert!(rows[50].ends_with("@1000000000 -"));
        assert!(rows[51].ends_with(" - -"));
    }
}
