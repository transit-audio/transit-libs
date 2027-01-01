mod oracle;

#[test]
fn source_spans_and_typed_extensions() {
    let input = b"MThd\0\0\0\x07\0\x01\0\x01\0\x60!JUNK\0\0\0\x01?MTrk\0\0\0\x0e\x80\x81\x00\xff\x51\x04\x07\xa1\x20\xcc\x00\xff\x2f\x00";
    let f = File::parse(input, Limits::UNLIMITED).unwrap();
    assert_eq!(f.header_extension(), b"!");
    assert_eq!(f.chunks().nth(1).unwrap().payload, b"?");
    let t = f.tracks().next().unwrap();
    assert_eq!(t.chunk().ordinal, 2);
    let e = t.events().next().unwrap();
    assert!(e.nonminimal);
    assert_eq!((e.tick, e.offset), (128, 32));
    assert_eq!(e.kind.meta(), Some((smf::Meta::Tempo(500_000), &[0xcc][..])));
    let mut corrupted = *input;
    corrupted[38..41].fill(0);
    let err = File::parse(&corrupted, Limits::UNLIMITED).unwrap_err();
    assert_eq!((err.chunk, err.track, err.event, err.tick), (Some(2), Some(0), Some(0), Some(128)));
    assert_eq!(err.reason, Reason::Profile(smf::Profile::ZeroTempo));
}

#[test]
fn typed_refusal_is_atomic() {
    for event in [
        smf::Event { delta: 1, kind: Kind::Meta { ty: 3, payload: b"late" } },
        smf::Event { delta: 0, kind: Kind::Channel { channel: 0, message: Message::PitchBend(16_384) } },
        smf::Event { delta: 0x1000_0000, kind: Kind::Escape(&[]) },
        smf::Event { delta: 0, kind: Kind::Start(&[1]) },
    ] {
        let mut out = [0x55; 128];
        let tracks = &[&[event][..]];
        let err = smf::encoded_len(1, 960, tracks, Limits::UNLIMITED).unwrap_err();
        assert_eq!(smf::write(1, 960, tracks, Limits::UNLIMITED, &mut out), Err(err));
        assert_eq!(out, [0x55; 128]);
    }
}
use oracle::{Adapter, Ceiling, Fault, Limit, Problem, Report};
use transit_midi_file::{self as smf, File, Kind, Limits, Malformed, Message, Reason, Resource};

struct Bridge;
fn settings(limit: Ceiling) -> Limits {
    let mut l = Limits::UNLIMITED;
    if let Some((key, v)) = limit {
        match key {
            Limit::Input => l.input_bytes = v as usize,
            Limit::Output => l.output_bytes = v as usize,
            Limit::Chunks => l.chunks = v as usize,
            Limit::Tracks => l.tracks = v as usize,
            Limit::TrackBytes => l.track_bytes = v as usize,
            Limit::Events => l.events = v as usize,
            Limit::Payload => l.payload_bytes = v as usize,
            Limit::Ticks => l.ticks = v,
        }
    }
    l
}
fn fault(e: smf::Error) -> Fault {
    let problem = match e.reason {
        Reason::Malformed(m) => match m {
            Malformed::NotMidiFile => Problem::Signature,
            Malformed::Truncated { declared, available } | Malformed::TrackOverrun { declared, available } => Problem::Short(declared, available),
            Malformed::TrackCount { declared, found } => Problem::Count(declared as u16, found),
            Malformed::Interrupted { opening, .. } => Problem::Interrupted(opening),
            Malformed::Unterminated { opening } => Problem::Unclosed(opening),
            Malformed::EmbeddedTerminal => Problem::EarlyTerminal,
            Malformed::ExclusiveData(_) => Problem::ExclusiveData,
            _ => Problem::Malformed,
        },
        Reason::Unsupported(smf::Unsupported::Format(v) | smf::Unsupported::TimeCode(v)) => Problem::Unsupported(v),
        Reason::Profile(_) => Problem::Profile,
        Reason::Resource { resource, ceiling, .. } => Problem::Limit(
            match resource {
                Resource::InputBytes => Limit::Input,
                Resource::OutputBytes => Limit::Output,
                Resource::Events => Limit::Events,
                Resource::Chunks => Limit::Chunks,
                Resource::Tracks => Limit::Tracks,
                Resource::TrackBytes => Limit::TrackBytes,
                Resource::PayloadBytes => Limit::Payload,
                Resource::Ticks => Limit::Ticks,
            },
            ceiling,
        ),
    };
    Fault { problem, offset: e.offset, track: e.track, event: e.event }
}
fn identity(k: Kind) -> Vec<u8> {
    use Message::*;
    match k {
        Kind::Channel { channel: c, message } => match message {
            NoteOn { key, velocity } => vec![0x90 | c, key, velocity],
            NoteOff { key, velocity } => vec![0x80 | c, key, velocity],
            PolyPressure { key, pressure } => vec![0xa0 | c, key, pressure],
            ControlChange { controller, value } => vec![0xb0 | c, controller, value],
            ProgramChange(v) => vec![0xc0 | c, v],
            ChannelPressure(v) => vec![0xd0 | c, v],
            PitchBend(v) => vec![0xe0 | c, (v & 127) as u8, (v >> 7) as u8],
        },
        Kind::Meta { ty, payload } => [&[255, ty][..], payload].concat(),
        Kind::Start(p) => [&[240][..], p].concat(),
        Kind::Continue(p) | Kind::Escape(p) => [&[247][..], p].concat(),
    }
}
impl Adapter for Bridge {
    fn read(input: &[u8], limit: Ceiling) -> Result<Report, Fault> {
        let f = File::parse(input, settings(limit)).map_err(fault)?;
        let events: Vec<_> = f
            .tracks()
            .flat_map(|t| t.events())
            .map(|e| oracle::Event {
                track: e.track,
                ordinal: e.ordinal,
                offset: e.offset,
                delta: e.delta,
                tick: e.tick,
                identity: identity(e.kind),
                continuation: matches!(e.kind, Kind::Continue(_)),
            })
            .collect();
        assert_eq!(events.len(), f.event_count());
        Ok(Report { format: f.format(), division: f.division(), tracks: f.track_count() as u16, count: f.event_count(), events })
    }
    fn count(input: &[u8]) -> Result<usize, Fault> {
        let f = File::parse(input, Limits::UNLIMITED).map_err(fault)?;
        assert_eq!(f.tracks().flat_map(|track| track.events()).count(), f.event_count());
        Ok(f.event_count())
    }
    fn rewrite(input: &[u8], limit: Ceiling, dest: &mut [u8]) -> Result<usize, Fault> {
        File::parse(input, Limits::UNLIMITED).and_then(|f| f.write(settings(limit), dest)).map_err(fault)
    }
    fn compose(limit: Ceiling, dest: &mut [u8]) -> Result<usize, Fault> {
        let program = |delta, v| smf::Event { delta, kind: Kind::Channel { channel: 5, message: Message::ProgramChange(v) } };
        smf::write(1, 96, &[&[program(128, 3), program(0, 127)]], settings(limit), dest).map_err(fault)
    }
}
#[test]
fn conformance() {
    oracle::qualify::<Bridge>();
}
#[test]
fn mutations() {
    oracle::hostile::<Bridge>();
}
#[test]
fn million_read() {
    oracle::million_read::<Bridge>();
}
#[test]
fn million_write() {
    oracle::million_write::<Bridge>();
}
