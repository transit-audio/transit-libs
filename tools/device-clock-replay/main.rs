//! Offline, external replay of the public measurement API. Never loads DAW code.
#![forbid(unsafe_code)]
use std::{collections::BTreeMap, env, fs, path::Path, str::FromStr};
use transit_time_device_clock::{Direction, Estimator, FitError, Info, Key, Observation, Quality, ReadError, Snapshot, Update};

const PROFILE: &str = concat!(
    "profile horizon_ns=100000000 fit_points=64 fit_spacing_ns=4000000 min_fit_span_ns=100000000 ",
    "step_recovery_points=4 rate_gate=0.995..1.005 host_slope_gate=0.995..1.005 ",
    "max_residual_ns=2000000 max_estimate_backstep_ns=2000000 lane=128 drain=128"
);

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|l| !l.is_empty() && !l.starts_with('#'))
}

fn value<'a>(field: &'a str, name: &str) -> &'a str {
    let (key, v) = field.split_once('=').unwrap();
    assert_eq!(key, name);
    v
}

fn parse<T: FromStr>(s: &str) -> T {
    s.parse().unwrap_or_else(|_| panic!("bad value {s}"))
}

fn optional(s: &str) -> Option<u64> {
    (s != "none").then(|| parse(s))
}

fn direction(s: &str) -> Direction {
    match s {
        "input" => Direction::Input,
        "output" => Direction::Output,
        _ => panic!("bad direction {s}"),
    }
}

fn key_text(k: Key) -> String {
    let dir = match k.direction {
        Direction::Input => "input",
        Direction::Output => "output",
    };
    format!("{}/{}/{dir}", k.generation, k.domain)
}

fn key_arg(s: &str) -> Key {
    let mut f = value(s, "key").split('/');
    let key = Key { generation: parse(f.next().unwrap()), domain: parse(f.next().unwrap()), direction: direction(f.next().unwrap()) };
    assert!(f.next().is_none());
    key
}

fn observation(key: Key, f: &[&str]) -> Observation {
    assert_eq!(f.len(), 9);
    Observation {
        key,
        first_frame: parse(value(f[0], "first_frame")),
        frames: parse(value(f[1], "frames")),
        nominal_hz: parse(value(f[2], "rate")),
        host_ns: parse(value(f[3], "host")),
        backend_callback_ns: parse(value(f[4], "bcb")),
        backend_frame_ns: parse(value(f[5], "bfr")),
        quality: match value(f[6], "quality") {
            "Invalid" => Quality::Invalid,
            "Arrival" => Quality::Arrival,
            "BackendEstimate" => Quality::BackendEstimate,
            "Measured" => Quality::Measured,
            other => panic!("bad quality {other}"),
        },
        source_uncertainty_ns: optional(value(f[7], "unc")),
        discontinuity: match value(f[8], "disc") {
            "1" => true,
            "0" => false,
            _ => panic!("bad flag"),
        },
    }
}

struct Oracle<'a> {
    case: &'a str,
    records: std::vec::IntoIter<&'a str>,
    totals: &'a mut BTreeMap<String, usize>,
}

impl Oracle<'_> {
    fn check(&mut self, seq: usize, kind: &str, stream: &str, data: String) {
        let line = self.records.next().unwrap_or("<eof>");
        let mut fields =
            line.split_ascii_whitespace().filter(|s| !(kind == "step" && s.starts_with("pin=") || kind == "read" && s.starts_with("settled=")));
        let actual = format!("{seq} {kind} {stream} {data}");
        let mut got = actual.split_ascii_whitespace();
        loop {
            let (a, b) = (fields.next(), got.next());
            if a != b {
                panic!(
                    "{} seq={seq} stream={stream} {kind}: first differing field expected {a:?}, got {b:?}\nexpected: {line}\nactual: {actual}",
                    self.case
                );
            }
            if a.is_none() {
                break;
            }
        }
        *self.totals.entry(kind.into()).or_default() += 1;
    }
}

#[test]
#[should_panic(expected = "control seq=7 stream=out map: first differing field expected Some(\"offset=8000000000000000\")")]
fn detect_signed_zero_in_the_first_differing_field() {
    let records = vec!["7 map out rev=1 offset=8000000000000000 npf=0000000000000001"].into_iter();
    let mut totals = BTreeMap::new();
    let mut oracle = Oracle { case: "control", records, totals: &mut totals };
    oracle.check(7, "map", "out", "rev=1 offset=0000000000000000 npf=0000000000000000".into());
}

fn map_record(m: Info) -> String {
    let unc = m.source_uncertainty_ns.map_or_else(|| "none".into(), |x| x.to_string());
    format!(
        concat!(
            "key={} rev={} quality={:?} unc={} residual={:016x} npf={:016x} offset={:016x} ",
            "frame_origin={} host_origin={} first_frame={} last_frame={} observed_at={} valid_until={} fs_per_frame={}"
        ),
        key_text(m.key),
        m.revision,
        m.quality,
        unc,
        m.residual_ns.to_bits(),
        m.period_ns.to_bits(),
        m.offset_ns.to_bits(),
        m.first_frame,
        m.host_origin_ns,
        m.first_frame,
        m.last_frame,
        m.observed_at_ns,
        m.valid_until_ns,
        m.fs_per_frame
    )
}

fn identity(snapshot: Option<Snapshot>) -> String {
    snapshot.map_or_else(|| "none".into(), |s| format!("{}#{}", s.info().key.generation, s.info().revision))
}

// Project the more specific API outcomes to the original wire vocabulary.
fn outcome(u: Update) -> &'static str {
    match u {
        Update::Fitted => "ok",
        Update::Foreign => "error=WrongClock",
        Update::Invalid | Update::AcquisitionBreak | Update::Rejected(FitError::ZeroSpread) => "error=Invalid",
        Update::Warmup => "error=WarmingUp",
        Update::Reordered => "error=Reordered",
        Update::Discontinuity | Update::Rejected(FitError::Rate | FitError::Residual | FitError::InvalidSlope) => "error=Discontinuity",
        Update::Rejected(FitError::Arithmetic | FitError::RevisionOverflow) => "error=Arithmetic",
    }
}

#[derive(Default, Clone, Copy)]
struct Publication {
    snapshot: Option<Snapshot>,
    dropped: u64,
    zero: u64,
}

struct Stream {
    key: Key,
    fit: Estimator,
    next: u64,
    pending: Vec<(usize, Observation)>,
    dropped: u64,
    zero: u64,
    published: Publication,
    held: Option<Snapshot>,
    closed: bool,
}

impl Stream {
    fn new(key: Key) -> Self {
        Self {
            key,
            fit: Estimator::new(key),
            next: 0,
            pending: Vec::new(),
            dropped: 0,
            zero: 0,
            published: Publication::default(),
            held: None,
            closed: false,
        }
    }

    fn step(&mut self, seq: usize, name: &str, now: &str, oracle: &mut Oracle<'_>) {
        oracle.check(seq, "step", name, format!("now={now} drained={}", self.pending.len()));
        for (id, obs) in self.pending.drain(..) {
            let u = self.fit.update(obs);
            let snapshot = self.fit.snapshot();
            let revision = snapshot.as_ref().map_or_else(|_| "none".into(), |s| format!("rev={}", s.info().revision));
            let result = if u == Update::Fitted { format!("ok {revision}") } else { outcome(u).into() };
            oracle.check(seq, "fit", name, format!("obs={id} outcome={result} map={revision}"));
            let ctx = format!("{} seq={seq} stream={name} obs={id}", oracle.case);
            assert_eq!(u == Update::AcquisitionBreak, obs.quality == Quality::Invalid && obs.discontinuity, "{ctx} break");
            if u == Update::Warmup {
                assert_eq!(snapshot.err(), Some(ReadError::Warmup), "{ctx} warmup");
            } else if matches!(u, Update::Invalid | Update::AcquisitionBreak | Update::Discontinuity | Update::Rejected(_)) {
                assert_eq!(snapshot.err(), Some(ReadError::Absent), "{ctx} absent");
            }
            if u == Update::Fitted {
                let m = snapshot.unwrap().info();
                oracle.check(seq, "map", name, map_record(m));
                assert_eq!(m.revision, self.fit.counts().fitted, "{ctx} fitted");
                assert_eq!(m.observed_frame, obs.first_frame, "{ctx} observed_frame");
                assert_eq!(m.span_ns, m.observed_at_ns - m.host_origin_ns, "{ctx} span_ns");
            }
        }
        let snapshot = self.fit.snapshot().ok().filter(|s| now_valid(s, optional(now)));
        self.published = Publication { snapshot, dropped: self.dropped, zero: self.zero };
    }

    fn read(&mut self, seq: usize, name: &str, now: &str, oracle: &mut Oracle<'_>) {
        let p = self.published;
        self.held = p.snapshot.filter(|s| now_valid(s, optional(now)));
        let c = self.fit.counts();
        let record = format!(
            concat!(
                "now={} map={} invalid={} stale_generation={} reordered={} discontinuities={} ",
                "rejected_fits={} dropped={} zero_frames={} exhausted=0"
            ),
            now,
            identity(self.held),
            c.invalid,
            c.foreign,
            c.reordered,
            c.discontinuities,
            c.rejected,
            p.dropped,
            p.zero
        );
        oracle.check(seq, "read", name, record);
        assert_eq!(c.invalidations(), c.invalid.saturating_add(c.discontinuities), "{} seq={seq} stream={name} invalidations", oracle.case);
    }

    fn convert(&self, seq: usize, name: &str, kind: &str, args: &[&str], oracle: &mut Oracle<'_>) {
        let key = args.get(2).map_or(self.key, |s| key_arg(s));
        let now = parse(value(args[0], "now"));
        let forward = kind == "f2h";
        let x = parse(value(args[1], if forward { "frame" } else { "host" }));
        let result = if let Some(s) = self.held {
            let result = if forward { s.frame_to_host(key, x, now) } else { s.host_to_frame(key, x, now) };
            match result {
                Ok(r) => {
                    let ctx = format!("{} seq={seq} stream={name} {kind}", oracle.case);
                    let frame = if forward { x } else { r.value };
                    assert_eq!(r.info, s.info(), "{ctx} info");
                    assert_eq!(r.conversion_uncertainty, None, "{ctx} conversion_uncertainty");
                    assert_eq!(Some(r.age_ns), now.checked_sub(s.info().observed_at_ns), "{ctx} age_ns");
                    assert_eq!(r.projected, frame > s.info().observed_frame, "{ctx} projected");
                    r.value.to_string()
                }
                Err(ReadError::OutsideCoverage) => "error=OutsideWindow".into(),
                Err(e) => format!("error={e:?}"),
            }
        } else {
            "nomap".into()
        };
        oracle.check(seq, kind, name, format!("key={} snapshot={} now={now} {} -> {result}", key_text(key), identity(self.held), args[1]));
    }
}

fn now_valid(s: &Snapshot, now: Option<u64>) -> bool {
    let m = s.info();
    now.is_some_and(|n| (m.observed_at_ns..=m.valid_until_ns).contains(&n))
}

fn replay(path: &Path, totals: &mut BTreeMap<String, usize>) {
    let case = path.file_stem().unwrap().to_str().unwrap();
    let trace = fs::read_to_string(path).unwrap();
    let expected = fs::read_to_string(path.with_extension("expected")).unwrap();
    let mut input = lines(&trace);
    let mut output = lines(&expected);
    for line in ["format transit-device-clock-replay/1", &format!("case {case}")] {
        assert_eq!(input.next(), Some(line));
        assert_eq!(output.next(), Some(line));
    }
    let source = input.next().unwrap().strip_prefix("source ").unwrap();
    assert_eq!(output.next().unwrap(), format!("expected-from {source}"));
    for line in ["host-origin synthetic", PROFILE, "preroll none"] {
        assert_eq!(input.next(), Some(line))
    }
    let mut declarations = BTreeMap::new();
    loop {
        let line = input.next().unwrap();
        if line == "events" {
            break;
        }
        if line.starts_with("note ") || line.starts_with("daw ") {
            continue;
        }
        let f: Vec<_> = line.split_ascii_whitespace().collect();
        assert_eq!(f[0], "stream");
        let key = Key {
            generation: parse(value(f[2], "generation")),
            domain: parse(value(f[3], "domain")),
            direction: direction(value(f[4], "direction")),
        };
        let hz: u32 = parse(value(f[5], "rate"));
        assert_eq!(f[6], "lane=128");
        assert!(declarations.insert(f[1], (key, hz)).is_none());
    }
    let records = output.filter(|s| !s.split_ascii_whitespace().nth(1).is_some_and(|tag| tag.starts_with("daw."))).collect::<Vec<_>>().into_iter();
    let mut oracle = Oracle { case, records, totals };
    let mut streams = BTreeMap::new();
    let mut seq = 0;
    loop {
        let line = input.next().unwrap();
        if line == "end" {
            break;
        }
        seq += 1;
        let f: Vec<_> = line.split_ascii_whitespace().collect();
        assert_eq!(parse::<usize>(f[0]), seq, "{case} sequence");
        let kind = f[1];
        if kind.starts_with("daw.") && kind != "daw.render" {
            continue;
        }
        let name = f[2];
        let args = &f[3..];
        if kind == "open" {
            let (key, hz) = declarations[name];
            assert!(streams.insert(name, Stream::new(key)).is_none());
            oracle.check(seq, kind, name, format!("key={} rate={hz} lane=128", key_text(key)));
            continue;
        }
        let s = streams.get_mut(name).unwrap();
        assert!(!s.closed || matches!(kind, "f2h" | "h2f"));
        match kind {
            "close" => {
                s.closed = true;
                oracle.check(seq, kind, name, String::new())
            }
            "obs" | "lost" => {
                let first: u64 = parse(value(args[0], "first_frame"));
                let frames: u32 = parse(value(args[1], "frames"));
                assert_eq!(first, s.next, "{case} seq={seq} stream={name} first_frame");
                s.next = s.next.checked_add(u64::from(frames)).expect("ordinal exhaustion unsupported");
                let status = if kind == "lost" {
                    s.dropped += 1;
                    ""
                } else {
                    let obs = observation(s.key, args);
                    if frames == 0 {
                        s.zero += 1;
                        "zero"
                    } else if s.pending.len() == 128 {
                        s.dropped += 1;
                        "dropped"
                    } else {
                        s.pending.push((seq, obs));
                        "published"
                    }
                };
                oracle.check(seq, kind, name, status.into());
            }
            "step" => s.step(seq, name, value(args[0], "now"), &mut oracle),
            "read" | "daw.render" => s.read(seq, name, value(args[0], "now"), &mut oracle),
            "f2h" | "h2f" => s.convert(seq, name, kind, args, &mut oracle),
            _ => panic!("{case} seq={seq} unknown event {kind}"),
        }
    }
    assert!(input.next().is_none());
    assert!(!streams.is_empty(), "{case} no streams opened");
    assert_eq!(oracle.records.next(), Some("end"), "{case} unconsumed output");
    assert!(oracle.records.next().is_none());
    println!("{case} source={source} events={seq} ok");
}

fn main() {
    let directory = env::args_os().nth(1).expect("supply the replay directory");
    let mut traces = Vec::new();
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "trace") {
            traces.push(path)
        } else if path.extension().is_some_and(|e| e == "expected") {
            assert!(path.with_extension("trace").is_file(), "orphan {path:?}")
        }
    }
    traces.sort();
    assert!(!traces.is_empty(), "no replay traces");
    let mut totals = BTreeMap::new();
    for path in &traces {
        replay(path, &mut totals)
    }
    println!("{} cases {totals:?}", traces.len());
}
