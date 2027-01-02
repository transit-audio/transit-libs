use transit_audio_file_wav::{
    AccessError, Cursor, DeliveryState, Descriptor, Dimension, Entry, Finding, Inspector, Limits, Request, Revision, Selection, Span, Status, Window,
};

const SOURCE: Revision = Revision(71);
const AUDIO: Span = Span { start: 44, end: 60 };

fn fixture() -> Vec<u8> {
    // Four stereo PCM16 frames at 8 kHz. Every sample uses distinct bytes.
    let mut bytes = b"RIFF\x34\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
    bytes.extend_from_slice(&8_000_u32.to_le_bytes());
    bytes.extend_from_slice(&32_000_u32.to_le_bytes());
    bytes.extend_from_slice(b"\x04\0\x10\0data\x10\0\0\0");
    for sample in [0x0102_i16, -0x0304, 0x1516, -0x1718, -0x292a, 0x2b2c, -0x3d3e, 0x3f40] {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

fn window(at: u64, bytes: &[u8]) -> Window<'_> {
    Window { revision: SOURCE, at, bytes }
}

fn inspect(bytes: &[u8]) -> Selection {
    let mut records = [Descriptor::EMPTY; 4];
    let mut entries = [Entry::EMPTY; 1];
    let mut findings = [Finding::EMPTY; 4];
    let mut inspector = Inspector::new(SOURCE, 0, Some(bytes.len() as u64), Limits::UNLIMITED, &mut records, &mut entries, &mut findings).unwrap();
    assert_eq!(inspector.submit(window(0, bytes)).unwrap(), Status::Complete);
    assert!(inspector.report().clean());
    let selection = inspector.select(SOURCE, 0, AUDIO).unwrap();
    assert_eq!((selection.first(), selection.end()), (0, 4));
    selection
}

fn request(start: u64, count: u64) -> Request {
    Request { start, count, capacity: count, confirmed_end: None }
}

fn stage_prefix(cursor: &mut Cursor<'_>, bytes: &[u8]) {
    let part = cursor.read(window(44, &bytes[44..47]), request(0, 2)).unwrap();
    assert!(matches!(part.state, DeliveryState::Need(_)));
    assert!(part.staged.is_empty());
    assert!(part.direct.is_empty());
    assert_eq!(cursor.usage().get(Dimension::Examined), 3);
}

fn read_target(cursor: &mut Cursor<'_>, bytes: &[u8]) {
    cursor.seek(SOURCE, 2).unwrap();
    let target = cursor.read(window(52, &bytes[52..]), request(2, 2)).unwrap();
    assert_eq!(target.state, DeliveryState::Complete);
    assert!(target.staged.is_empty());
    assert_eq!(target.direct, &bytes[52..60]);
}

#[test]
fn rejected_seeks_preserve_split_stereo_frame() {
    let bytes = fixture();
    let selection = inspect(&bytes);
    for (revision, frame, limits) in
        [(SOURCE, 5, Limits::UNLIMITED), (Revision(72), 2, Limits::UNLIMITED), (SOURCE, 2, Limits::UNLIMITED.with(Dimension::Travel, 0))]
    {
        let mut scratch = [0; 4];
        let mut cursor = selection.cursor(SOURCE, &mut scratch, limits).unwrap();
        stage_prefix(&mut cursor, &bytes);
        let before = cursor.position();
        match cursor.seek(revision, frame).unwrap_err() {
            AccessError::PastEnd => assert_eq!(frame, 5),
            AccessError::Stale => assert_ne!(revision, SOURCE),
            AccessError::Refused(r) => {
                assert_eq!((revision, frame), (SOURCE, 2));
                assert_eq!((r.dimension, r.used, r.additional, r.ceiling), (Dimension::Travel, 0, 5, 0));
            }
            other => panic!("unexpected seek refusal: {other:?}"),
        }
        assert_eq!(cursor.position(), before);
        assert_eq!(cursor.usage().get(Dimension::Examined), 3);
        assert_eq!(cursor.usage().get(Dimension::Travel), 0);

        // Supply only the missing byte and one more frame. The original
        // prefix is inaccessible except through the cursor's scratch.
        let resumed = cursor.read(window(47, &bytes[47..52]), request(0, 2)).unwrap();
        assert_eq!(resumed.state, DeliveryState::Complete);
        assert_eq!(resumed.staged, &bytes[44..48]);
        assert_eq!(resumed.direct, &bytes[48..52]);
        assert_eq!(cursor.usage().get(Dimension::Examined), 8);

        cursor.begin_batch(SOURCE, Limits::UNLIMITED).unwrap();
        cursor.seek(SOURCE, 0).unwrap();
        read_target(&mut cursor, &bytes);
        assert_eq!(cursor.usage().get(Dimension::Examined), 8);
    }
}

#[test]
fn successful_seek_discards_prefix_without_refunding_input() {
    let bytes = fixture();
    let selection = inspect(&bytes);
    let mut scratch = [0; 4];
    let mut cursor = selection.cursor(SOURCE, &mut scratch, Limits::UNLIMITED).unwrap();
    stage_prefix(&mut cursor, &bytes);
    read_target(&mut cursor, &bytes);
    assert_eq!(cursor.usage().get(Dimension::Examined), 11);
    assert!(cursor.usage().get(Dimension::Travel) > 0);
}
