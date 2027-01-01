use transit_midi_file::*;

const FREE: Limits = Limits::UNLIMITED;
const END: &[u8] = &[0, 255, 47, 0];

fn file(count: u8, bodies: &[&[u8]]) -> Vec<u8> {
    let mut out = vec![77, 84, 104, 100, 0, 0, 0, 6, 0, 1, 0, count, 0, 96];
    for body in bodies {
        out.extend(b"MTrk");
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(*body);
    }
    out
}

fn fault(body: &[u8]) -> Error {
    File::parse(&file(1, &[body]), FREE).unwrap_err()
}

#[test]
fn extent_and_count_diagnostics() {
    let absent = File::parse(&file(2, &[END]), FREE).unwrap_err();
    assert_eq!((absent.offset, absent.reason), (26, Reason::Malformed(Malformed::TrackCount { declared: 2, found: 1 })));
    let extra = File::parse(&file(1, &[END, END]), FREE).unwrap_err();
    assert_eq!((extra.offset, extra.reason), (26, Reason::Malformed(Malformed::TrackCount { declared: 1, found: 2 })));
    let mut cut = file(1, &[END]);
    cut.pop();
    let e = File::parse(&cut, FREE).unwrap_err();
    assert_eq!((e.offset, e.reason), (25, Reason::Malformed(Malformed::Truncated { declared: 4, available: 3 })));
    let e = File::parse(&file(2, &[&[7, 0x90, 42], END]), FREE).unwrap_err();
    assert_eq!((e.offset, e.tick, e.reason), (25, Some(7), Reason::Malformed(Malformed::TrackOverrun { declared: 1, available: 0 })));
    let report: &dyn std::error::Error = &e;
    assert!(report.to_string().contains("byte 25, track 0, event 0, tick 7"));
}

#[test]
fn deltas_and_lengths() {
    for prefix in [&[9, 0xc0, 1][..], &[9, 0xc0, 1, 3, 255, 1]] {
        let body = [prefix, &[128, 128, 128, 129, 0]].concat();
        let e = fault(&body);
        assert_eq!(e.reason, Reason::Malformed(Malformed::VlqTooLong));
        assert_eq!(e.offset, 22 + prefix.len() + 3);
        assert_eq!(e.tick, Some(if prefix.len() == 3 { 9 } else { 12 }));
    }
    let input = file(1, &[&[129, 0, 255, 47, 0]]);
    let f = File::parse(&input, FREE).unwrap();
    let event = f.tracks().next().unwrap().events().next().unwrap();
    assert_eq!((event.delta, event.nonminimal), (128, false));
    let mut out = [0; 32];
    assert_eq!(f.encoded_len(FREE), Ok(27));
    assert_eq!(f.write(FREE, &mut out), Ok(27));
    assert_eq!(&out[..27], input);
}

#[test]
fn exclusive_origin_and_sequence_placement() {
    for packet in [&[0, 240, 1, 247][..], &[0, 247, 0]] {
        let e = fault(&[packet, &[0, 255, 0, 2, 0, 1], END].concat());
        assert_eq!(e.reason, Reason::Malformed(Malformed::SequencePosition));
    }
    for tail in [&[][..], END] {
        let e = fault(&[&[5, 240, 0, 9, 255, 1, 0][..], tail].concat());
        assert_eq!((e.offset, e.event, e.tick, e.reason), (23, Some(0), Some(5), Reason::Malformed(Malformed::Unterminated { opening: 23 })));
    }
    let e = refusal(&[event(Kind::Start(&[])), event(Kind::Continue(&[]))], FREE);
    assert_eq!((e.offset, e.event, e.tick, e.reason), (23, Some(0), Some(7), Reason::Malformed(Malformed::Unterminated { opening: 23 })));
}

#[test]
fn typed_fields_and_extensions() {
    use Meta::*;
    let text = &[0xfe, 0, 33][..];
    let cases: &[(u8, &[u8], Meta<'_>, &[u8])] = &[
        (0, &[1, 2, 42], Sequence(258), &[42]),
        (1, text, Text(text), &[]),
        (2, text, Copyright(text), &[]),
        (3, text, Name(text), &[]),
        (4, text, Instrument(text), &[]),
        (5, text, Lyric(text), &[]),
        (6, text, Marker(text), &[]),
        (7, text, Cue(text), &[]),
        (32, &[15, 42], Prefix(15), &[42]),
        (47, &[42], End, &[42]),
        (81, &[1, 2, 3, 42], Tempo(0x010203), &[42]),
        (84, &[0x65, 12, 13, 14, 15, 42], Offset { rate: 3, hour: 5, minute: 12, second: 13, frame: 14, fraction: 15 }, &[42]),
        (88, &[7, 3, 24, 8, 42], TimeSignature { numerator: 7, denominator_exponent: 3, clocks: 24, thirty_seconds: 8 }, &[42]),
        (89, &[253, 1, 42], Key { sharps: -3, minor: true }, &[42]),
        (89, &[2, 0], Key { sharps: 2, minor: false }, &[]),
        (33, text, Unknown { ty: 33, payload: text }, &[]),
    ];
    for &(ty, payload, value, extra) in cases {
        let mut body = vec![0, 255, ty, payload.len() as u8];
        body.extend(payload);
        if ty != 47 {
            body.extend(END);
        }
        let input = file(1, &[&body]);
        let f = File::parse(&input, FREE).unwrap();
        let e = f.tracks().next().unwrap().events().next().unwrap();
        assert_eq!(e.kind.meta(), Some((value, extra)));
    }
    let late = &[1, 0xc0, 3, 1, 255, 84, 5, 0, 0, 0, 0, 0, 0, 255, 47, 0];
    File::parse(&file(1, &[late]), FREE).unwrap();
    assert_eq!(File::parse(&file(2, &[END, late]), FREE).unwrap_err().reason, Reason::Malformed(Malformed::OffsetTrack));
}

fn event(kind: Kind<'_>) -> Event<'_> {
    Event { delta: 7, kind }
}
fn refusal(events: &[Event<'_>], limits: Limits) -> Error {
    let mut out = [0xa5; 64];
    let e = encoded_len(1, 96, &[events], limits).unwrap_err();
    assert_eq!(write(1, 96, &[events], limits, &mut out), Err(e));
    assert_eq!(out, [0xa5; 64]);
    e
}

#[test]
fn writer_only_errors_are_atomic() {
    use Message::*;
    let channel = |channel, message| event(Kind::Channel { channel, message });
    for (bad, reason) in [
        (channel(16, ProgramChange(0)), Malformed::Channel(16)),
        (channel(0, ProgramChange(128)), Malformed::Data(128)),
        (channel(1, PitchBend(16384)), Malformed::Bend(16384)),
        (channel(1, PitchBend(32768)), Malformed::Bend(32768)),
        (event(Kind::Continue(&[])), Malformed::UnexpectedContinuation),
    ] {
        assert_eq!(refusal(&[bad], FREE).reason, Reason::Malformed(reason));
    }
    for (first, reason) in [(Kind::Start(&[]), Malformed::EscapeDuringExclusive), (Kind::Meta { ty: 47, payload: &[] }, Malformed::AfterEnd)] {
        assert_eq!(refusal(&[event(first), event(Kind::Escape(&[]))], FREE).reason, Reason::Malformed(reason));
    }
    let mut bad = channel(0, ProgramChange(1));
    bad.delta = 0x1000_0000;
    assert_eq!(refusal(&[bad], FREE).reason, Reason::Malformed(Malformed::Delta(bad.delta)));
}

#[test]
fn inclusive_limits_and_synthesized_end() {
    let events = &[event(Kind::Meta { ty: 1, payload: b"xy" })][..];
    let exact = Limits { input_bytes: 32, output_bytes: 32, payload_bytes: 2, events: 2, chunks: 2, ..FREE };
    let mut out = [0; 32];
    assert_eq!(encoded_len(1, 96, &[events], exact), Ok(32));
    assert_eq!(write(1, 96, &[events], exact, &mut out), Ok(32));
    assert_eq!(out.as_slice(), file(1, &[&[7, 255, 1, 2, 120, 121, 0, 255, 47, 0]]));
    for (limit, resource, required, ceiling) in [
        (Limits { input_bytes: 31, ..exact }, Resource::InputBytes, 32, 31),
        (Limits { output_bytes: 31, ..exact }, Resource::OutputBytes, 32, 31),
        (Limits { payload_bytes: 1, ..exact }, Resource::PayloadBytes, 2, 1),
        (Limits { events: 1, ..exact }, Resource::Events, 2, 1),
        (Limits { chunks: 0, ..exact }, Resource::Chunks, 1, 0),
    ] {
        let e = refusal(events, limit);
        assert_eq!(e.reason, Reason::Resource { resource, required, ceiling });
        if matches!(resource, Resource::Chunks | Resource::Events) {
            let parsed = File::parse(&out, limit).unwrap_err();
            assert_eq!(e, parsed);
            assert_eq!((e.offset, e.tick), if resource == Resource::Chunks { (0, None) } else { (28, Some(7)) });
        }
    }
}
