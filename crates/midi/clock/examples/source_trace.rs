//! Replay a versioned source trace. See docs/trace.md for the format.
use std::io::{self, BufRead, Write};
use std::process::ExitCode;
use transit_midi_clock::{
    PeriodChoice, Settings, Trigger,
    source::*,
    wire::{Message, SongPosition},
};

type Result<T> = std::result::Result<T, String>;

fn number<T: std::str::FromStr>(s: &str) -> Result<T> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) || (s.len() > 1 && s.starts_with('0')) {
        return Err(format!("expected unsigned decimal, got {s:?}"));
    }
    s.parse().map_err(|_| format!("out of range: {s}"))
}

fn header(fields: &[&str]) -> Result<Source> {
    let ["midi-clock", "1", generation, width, floor, rest @ ..] = fields else { return Err("expected midi-clock version 1 header".into()) };
    let trigger = match rest {
        [] => None,
        [r, k, g, c] => Some(Trigger { residual_ns: number(r)?, fraction: number(k)?, growth: number(g)?, consistency: number(c)? }),
        _ => return Err("expected zero or four trigger fields".into()),
    };
    let settings = Settings::new(number(width)?, number(floor)?, trigger).ok_or("invalid settings")?;
    Ok(Source::new(number(generation)?, settings))
}

fn mark(s: &str) -> Result<Option<u64>> {
    if s == "-" { Ok(None) } else { number(s).map(Some) }
}

fn scope(s: &str) -> Result<Loss> {
    match s {
        "pulses" => Ok(Loss::PulsesOnly),
        "transport" => Ok(Loss::PossibleTransport),
        _ => Err("invalid loss scope".into()),
    }
}

fn optional(x: Option<u64>) -> String {
    x.map_or_else(|| "-".into(), |n| n.to_string())
}
fn kind(k: Kind) -> &'static str {
    match k {
        Kind::Start => "start",
        Kind::Continue => "continue",
    }
}
fn intent(i: Intent) -> String {
    format!("{},{},{}", i.ordinal, kind(i.kind), optional(i.watermark))
}
fn count(c: Count) -> String {
    format!(
        "{},{},{},{},{},{},{},{},{},{}",
        c.generation,
        c.identity,
        intent(c.intent),
        optional(c.base),
        c.last,
        c.end_unplaced,
        c.discontinuity,
        c.suspended,
        optional(c.offset()),
        optional(c.total())
    )
}
fn position(p: PositionFact) -> String {
    format!("{},{},{},{},{}", p.position.value(), p.ordinal, optional(p.watermark), p.pending.map_or("-", kind), optional(p.active))
}
fn action(a: Action) -> String {
    match a {
        Action::Pending(i) => format!("pending,{}", intent(i)),
        Action::IgnoredContinue => "ignored-continue".into(),
        Action::AlreadyStopped => "already-stopped".into(),
        Action::Stopped => "stopped".into(),
        Action::Position(p) => format!("position,{}", position(p)),
        Action::Loss(Loss::PulsesOnly) => "lost-pulses".into(),
        Action::Loss(Loss::PossibleTransport) => "lost-transport".into(),
        Action::Reopened => "reopened".into(),
        Action::IdlePulse => "idle".into(),
        Action::Opened { count: c, position: p } => format!("opened,{},{}", count(c), p.map_or_else(|| "-".into(), position)),
        Action::Advanced { count: c, resumed } => format!("advanced,{},{}", count(c), resumed),
    }
}

fn reject(e: Reject) -> String {
    match e {
        Reject::Foreign => "foreign generation",
        Reject::SameGeneration => "same generation",
        Reject::InputOrder => "input order",
        Reject::ReceiptOrder => "receipt order",
        Reject::SerialOrder => "serial order",
        Reject::Watermark => "watermark",
        Reject::Exhausted => "exhausted",
        Reject::MissingPulse => "missing pulse",
    }
    .into()
}

fn step(s: &mut Source, fields: &[&str]) -> Result<String> {
    let [time, stamp, op, args @ ..] = fields else { return Err("expected time and operation".into()) };
    let mut at = number(time)?;
    let event = mark(stamp)?;
    if matches!(*op, "poll" | "reopen" | "cut") && event.is_some() {
        return Err("expected - for absent event time".into());
    }
    let generation = s.cadence().generation();
    let mut poll = None;
    let change = match (*op, args) {
        ("poll", []) => {
            poll = s.poll(generation, at).map_err(reject)?;
            None
        }
        ("reopen", [next]) => Some(s.reopen(number(next)?, at).map_err(reject)?),
        ("cut", [ordinal, loss, left]) => {
            let anchor = number(left)?;
            if anchor > at {
                return Err("anchor follows delivery".into());
            }
            let (effective, c) = s.ingest_untimed_loss(generation, number(ordinal)?, anchor, scope(loss)?).map_err(reject)?;
            at = effective;
            Some(c)
        }
        (_, [ordinal, tail @ ..]) => {
            let input = match (*op, tail) {
                ("clock", [serial]) => Input::Clock { serial: number(serial)?, stamp_ns: event.unwrap_or(at) },
                ("loss", [loss]) => Input::UnknownLoss(scope(loss)?),
                ("start" | "stop" | "continue", [w]) => {
                    let message = match *op {
                        "start" => Message::Start,
                        "stop" => Message::Stop,
                        _ => Message::Continue,
                    };
                    Input::Control { message, watermark: mark(w)? }
                }
                ("position", [w, p]) => Input::Control {
                    message: Message::Position(SongPosition::new(number(p)?).ok_or("song position out of range")?),
                    watermark: mark(w)?,
                },
                _ => return Err("unknown operation or wrong field count".into()),
            };
            Some(s.ingest(generation, number(ordinal)?, at, input).map_err(reject)?)
        }
        _ => return Err("unknown operation or wrong field count".into()),
    };
    let stall = poll.or_else(|| change.and_then(|c| c.prior_stall)).map_or_else(|| "-".into(), |st| format!("{},{}", st.instant_ns, st.identity));
    let retired = change.and_then(|c| c.retired).map_or_else(|| "-".into(), count);
    let gap = change.map_or(0, |c| c.gap);
    let fact = change.map_or_else(|| "poll".into(), |c| action(c.action));
    let query = if *op == "reopen" { 0 } else { at };
    Ok(format!("at={at} stall={stall} retired={retired} action={fact} gap={gap} {}", snapshot(s, query)))
}

fn snapshot(s: &Source, now: u64) -> String {
    let v = s.cadence();
    let choice = match v.period_choice(now) {
        Some(PeriodChoice::Current(p)) => format!("current,{},{}", p.p, p.q),
        Some(PeriodChoice::Held { period: p, admitted_ns: t }) => format!("held,{},{},{t}", p.p, p.q),
        None => "-".into(),
    };
    let phase = s.phase_point().map_or_else(|| "-".into(), |(i, t)| format!("{i},{t}"));
    let words = s.words().map(|w| w.to_string()).join(",");
    let events = v.events();
    format!(
        "choice={choice} phase={phase} tied={} rollback={} short={} truncated={} quarantine={} words={words}",
        events.tied,
        events.rollback,
        events.short,
        events.truncated,
        optional(v.quarantine_count().map(u64::from))
    )
}

fn replay(mut reader: impl BufRead, mut out: impl Write) -> Result<()> {
    let mut source = None;
    let mut bytes = Vec::new();
    for n in 1usize.. {
        bytes.clear();
        let fail = |e: String| format!("line {n}: {e}");
        let len = std::io::Read::take(&mut reader, 257).read_until(b'\n', &mut bytes).map_err(|e| fail(e.to_string()))?;
        if len == 0 {
            return if n == 1 { Err(fail("missing header".into())) } else { Ok(()) };
        }
        if len > 256 {
            return Err(fail("record exceeds 256 bytes".into()));
        }
        if bytes.last() == Some(&b'\n') {
            bytes.pop();
            if bytes.last() == Some(&b'\r') {
                bytes.pop();
            }
        }
        if !bytes.iter().all(|b| (32..=126).contains(b)) {
            return Err(fail("expected printable ASCII".into()));
        }
        let text = std::str::from_utf8(&bytes).map_err(|e| fail(e.to_string()))?;
        let fields: Vec<_> = text.split(' ').collect();
        let report = if let Some(s) = &mut source {
            step(s, &fields).map_err(fail)?
        } else {
            let s = header(&fields).map_err(fail)?;
            let report = snapshot(&s, 0);
            source = Some(s);
            report
        };
        writeln!(out, "{text} | {report}").map_err(|e| fail(e.to_string()))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut out = io::BufWriter::new(io::stdout().lock());
    match replay(io::stdin().lock(), &mut out).and_then(|()| out.flush().map_err(|e| e.to_string())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_ordered_facts() {
        let trace = "midi-clock 1 7 12 1250000 3000000 16384 16384 16384
0 0 position 1 0 16383
0 - start 2 0
0 - clock 3 1
20000001 20000000 clock 4 2
500000002 - poll
500000002 - cut 5 transport 20000001
500000002 - stop 6 -
500000002 - continue 7 2
500000003 500000000 loss 8 pulses
500000004 - reopen 8
0 - clock 1 1";
        let mut bytes = Vec::new();
        replay(trace.replace('\n', "\r\n").as_bytes(), &mut bytes).unwrap();
        let output = String::from_utf8(bytes).unwrap();
        let rows: Vec<_> = output.lines().collect();
        assert!(rows[3].contains("action=opened,7,3,2,start,0,1,1,false,false,false,0,1,16383,1,0,-,- "));
        assert!(rows[4].contains("choice=current,20000000,1 "));
        assert!(rows[5].contains("stall=500000002,3 "));
        assert!(rows[6].contains("at=500000002 stall=- retired=7,3,2,start,0,1,2,true,false,true,-,- action=lost-transport"));
        assert!(rows[8].contains("action=pending,7,continue,2 "));
        assert!(rows[9].contains("action=lost-pulses "));
        assert!(rows[10].contains("action=reopened gap=0 choice=-"));
        assert!(rows[11].contains("action=idle "));
        let recovered = rows.iter().map(|line| line.split_once(" | ").unwrap().0).collect::<Vec<_>>().join("\n");
        assert_eq!(recovered, trace);
        let mut second = Vec::new();
        replay(recovered.as_bytes(), &mut second).unwrap();
        assert_eq!(output.as_bytes(), second);
    }

    #[test]
    fn bad_records_stop_at_the_first_fault() {
        for line in ["", "midi-clock 2 1 12 1", "midi-clock 1 1 257 1", "midi-clock 1 1 4 0", "midi-clock 1 1 4 1 0 0 0 0"] {
            assert!(replay(line.as_bytes(), io::sink()).unwrap_err().starts_with("line 1:"));
        }
        for bad in [
            "",
            "1 - xx 1",
            "1 - poll extra",
            "1  - poll",
            "1 -\tpoll",
            "+1 - poll",
            "01 - poll",
            "1 - poll ",
            "1 - cut 2 pulse 1",
            "1 - cut 2 pulses 2",
            "1 1 cut 2 pulses 0",
            "1 1 poll",
            "1 - clock 2",
            "1 -1 clock 2 2",
            "1 2 clock 2 1",
            "1 - stop 1 1",
            "1 1 position 2 1 16384",
            "0 - poll",
            "18446744073709551616 - poll",
            "2 - reopen 7",
            "2 - stop 2 0",
            "1 - loss 2 -",
            &"a".repeat(257),
        ] {
            let trace = format!("midi-clock 1 7 12 1\n1 1 clock 1 1\n{bad}\n2 - poll\n");
            let mut out = Vec::new();
            let error = replay(trace.as_bytes(), &mut out).unwrap_err();
            assert!(error.starts_with("line 3:"), "{bad} {error}");
            assert_eq!(out.iter().filter(|&&x| x == b'\n').count(), 2);
        }
    }
}
