use transit_midi_file::{Event, File, Kind, Limits, Malformed, Message, Reason, Unsupported, encoded_len, write};

const LIMITS: Limits = Limits::UNLIMITED;

fn fixture(format: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
    let mut bytes = b"MThd\0\0\0\x06".to_vec();
    let count = u16::try_from(tracks.len()).unwrap();
    for field in [format, count, division] {
        bytes.extend(field.to_be_bytes());
    }
    for track in tracks {
        bytes.extend(b"MTrk");
        bytes.extend(u32::try_from(track.len()).unwrap().to_be_bytes());
        bytes.extend_from_slice(track);
    }
    bytes
}

fn refusal(bytes: &[u8]) -> transit_midi_file::Error {
    match File::parse(bytes, LIMITS) {
        Err(err) => err,
        Ok(_) => panic!("accepted invalid or unsupported input"),
    }
}

fn canonical(file: File<'_>) -> Vec<u8> {
    let len = file.encoded_len(LIMITS).unwrap();
    let mut bytes = vec![0xcc; len];
    assert_eq!(file.write(LIMITS, &mut bytes).unwrap(), len);
    bytes
}

fn meta(ty: u8, payload: &[u8]) -> Kind<'_> {
    Kind::Meta { ty, payload }
}

fn channel(message: Message) -> Kind<'static> {
    Kind::Channel { channel: 3, message }
}

fn check_tracks(bytes: &[u8], expected: &[&[(u64, Kind<'_>)]]) {
    let file = File::parse(bytes, LIMITS).unwrap();
    assert_eq!((file.format(), file.division()), (1, 480));
    assert_eq!(file.track_count(), expected.len());
    assert_eq!(file.event_count(), expected.iter().map(|t| t.len()).sum::<usize>());
    let mut tracks = file.tracks();
    for (index, &events) in expected.iter().enumerate() {
        let track = tracks.next().unwrap();
        assert_eq!(track.ordinal(), index);
        let mut tick = 0u64;
        let actual: Vec<_> = track
            .events()
            .enumerate()
            .map(|(ordinal, e)| {
                assert_eq!((e.track, e.ordinal), (index, ordinal));
                tick += u64::from(e.delta);
                assert_eq!(tick, e.tick);
                (e.tick, e.kind)
            })
            .collect();
        assert_eq!(actual, events);
    }
    assert!(tracks.next().is_none());
}

#[test]
fn simultaneous_tracks_keep_local_order_and_silence() {
    let input = fixture(
        1,
        480,
        &[
            b"\0\xff\x51\x03\x07\xa1\x20\
              \x80\x83\x60\xff\x51\x03\x06\x1a\x80\
              \0\xff\x70\x05\xff\0\xf7\x80\xfe\
              \x83\x60\xff\x2f\0",
            b"\0\x93\x3c\x64\
              \x83\x60\x3c\0\
              \0\x93\x40\x20\
              \0\x83\x40\x37\
              \0\xff\x51\x03\x09\x27\xc0\
              \x81\x70\xff\x2f\x01\xab",
        ],
    );
    let expected: &[&[(u64, Kind<'_>)]] = &[
        &[(0, meta(0x51, &[7, 161, 32])), (480, meta(0x51, &[6, 26, 128])), (480, meta(0x70, &[255, 0, 247, 128, 254])), (960, meta(0x2f, &[]))],
        &[
            (0, channel(Message::NoteOn { key: 60, velocity: 100 })),
            (480, channel(Message::NoteOn { key: 60, velocity: 0 })),
            (480, channel(Message::NoteOn { key: 64, velocity: 32 })),
            (480, channel(Message::NoteOff { key: 64, velocity: 55 })),
            (480, meta(0x51, &[9, 39, 192])),
            (720, meta(0x2f, &[171])),
        ],
    ];
    check_tracks(&input, expected);
    let first = canonical(File::parse(&input, LIMITS).unwrap());
    // One redundant delta group and one redundant channel status disappear.
    assert_eq!(first.len() + 2, input.len());
    check_tracks(&first, expected);
    assert_eq!(canonical(File::parse(&first, LIMITS).unwrap()), first);
}

#[test]
fn only_event_slices_can_omit_the_end() {
    let marker = Event { delta: 17, kind: meta(6, b"A") };
    let end = Event { delta: 128, kind: meta(0x2f, &[0xfe]) };
    let tracks: &[&[Event<'_>]] = &[&[marker], &[end]];
    let len = encoded_len(1, 480, tracks, LIMITS).unwrap();
    let mut out = vec![0xcc; len];
    assert_eq!(write(1, 480, tracks, LIMITS, &mut out).unwrap(), len);
    check_tracks(&out, &[&[(17, meta(6, b"A")), (17, meta(0x2f, &[]))], &[(128, meta(0x2f, &[0xfe]))]]);
    assert_eq!(canonical(File::parse(&out, LIMITS).unwrap()), out);

    let missing = fixture(1, 480, &[b"\x11\xff\x06\x01A"]);
    let err = refusal(&missing);
    assert_eq!(err.reason, Reason::Malformed(Malformed::MissingEnd));
}

#[test]
fn cancellation_is_malformed_and_valid_alternate_profiles_are_unsupported() {
    for reset in [b"\xff\x01\0".as_slice(), b"\xf0\x01\xf7", b"\xf7\0"] {
        let data = [b"\0\x93\x3c\x40\0", reset, b"\x01\x3c\0\0\xff\x2f\0"].concat();
        let bytes = fixture(1, 480, &[&data]);
        let err = refusal(&bytes);
        assert_eq!(err.reason, Reason::Malformed(Malformed::MissingStatus));
        assert_eq!((err.track, err.event, err.tick), (Some(0), Some(2), Some(1)));
    }
    for (format, division, reason) in [(2, 480, Unsupported::Format(2)), (1, 0xe728, Unsupported::TimeCode(0xe728))] {
        let bytes = fixture(format, division, &[b"\0\xff\x2f\0"]);
        let err = refusal(&bytes);
        assert_eq!(err.reason, Reason::Unsupported(reason));
    }
}

#[test]
fn invalid_second_track_leaves_the_entire_destination_untouched() {
    let tracks: &[&[Event<'_>]] =
        &[&[Event { delta: 1, kind: meta(6, b"B") }], &[Event { delta: 3, kind: meta(0x2f, &[]) }, Event { delta: 0, kind: meta(6, b"C") }]];
    let mut out = [0xa5; 128];
    let err = write(1, 480, tracks, LIMITS, &mut out).unwrap_err();
    assert_eq!(err.reason, Reason::Malformed(Malformed::AfterEnd));
    assert_eq!(out, [0xa5; 128]);
}
