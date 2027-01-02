use transit_audio_file_aiff::*;

const CURRENT: Revision = Revision(7);
const OTHER: Revision = Revision(7 + (1_u64 << 32));

// Hand-encoded 48 kHz stereo AIFF. Each channel has a distinct signed code.
const FILE: &[u8; 62] = b"FORM\0\0\0\x36AIFF\
    COMM\0\0\0\x12\0\x02\0\0\0\x02\0\x10\x40\x0e\xbb\x80\0\0\0\0\0\0\
    SSND\0\0\0\x10\0\0\0\0\0\0\0\0\
    \x80\0\x7f\xff\x12\x34\xff\xfe";

fn limits() -> Limits {
    Limits {
        extent: 128,
        inspected: 128,
        skipped: 128,
        chunks: 2,
        metadata_bytes: 0,
        descriptors: 0,
        requests: 32,
        channels: 2,
        frames: 32,
        block_bytes: 128,
        scratch: 128,
        work: 1024,
    }
}

fn window(revision: Revision, at: u64, bytes: &[u8]) -> Window<'_> {
    Window { revision, at, bytes }
}

fn complete(inspector: &mut Inspector<'_>) {
    while let Some(need) = inspector.need() {
        inspector.feed(window(CURRENT, need.offset, &FILE[need.offset as usize..]), true).unwrap();
    }
}

#[test]
fn inspection_keeps_split_header_across_stale_windows() {
    let mut ids = [[0x55; 4]; 2];
    let mut inspector = Inspector::new(CURRENT, SizeMode::Strict, limits(), Some(62), Some(&mut ids));
    let first = inspector.feed(window(CURRENT, 0, &FILE[..3]), false).unwrap();
    assert_eq!(first.consumed, 3);
    assert_eq!(first.need.unwrap().offset, 3);
    let usage = inspector.usage();
    let need = inspector.need();
    let omitted = inspector.omitted().unwrap().to_vec();
    for stale in [window(OTHER, u64::MAX, &[]), window(OTHER, 3, &[0; 59]), window(OTHER, 3, &FILE[3..])] {
        assert!(matches!(inspector.feed(stale, true), Err(Error::Stale)));
        assert_eq!(inspector.usage(), usage);
        assert_eq!(inspector.need(), need);
        assert_eq!(inspector.omitted().unwrap(), omitted);
        assert!(inspector.layout().is_none());
    }
    complete(&mut inspector);
    let layout = inspector.layout().unwrap();
    assert_eq!(layout.revision(), CURRENT);
    assert_eq!(layout.channels, 2);
    assert_eq!(layout.frames, 2);
    assert_eq!(layout.sound.as_ref().unwrap().audio, 54..62);
    let usage = inspector.usage();
    assert!(matches!(inspector.feed(window(OTHER, 62, &[]), true), Err(Error::Stale)));
    assert_eq!(inspector.usage(), usage);
    assert_eq!(inspector.layout().unwrap().revision(), CURRENT);
}

#[test]
fn stale_open_precedes_capacity_and_limits() {
    let mut inspector = Inspector::new(CURRENT, SizeMode::Strict, limits(), Some(62), None);
    complete(&mut inspector);
    let layout = inspector.layout().unwrap();
    let mut scratch = [0x77; 4];
    for size in [4, 0] {
        assert!(matches!(Reader::new(layout, OTHER, Padding::Reject, limits(), &mut scratch[..size]), Err(Error::Stale)));
        assert_eq!(scratch, [0x77; 4]);
    }
    let denied = Limits { channels: 0, scratch: 0, ..limits() };
    assert!(matches!(Reader::new(layout, OTHER, Padding::Reject, denied, &mut scratch), Err(Error::Stale)));
    assert_eq!(scratch, [0x77; 4]);
}

#[test]
fn stale_seek_and_reads_preserve_partial_stereo_frame() {
    let mut inspector = Inspector::new(CURRENT, SizeMode::Strict, limits(), Some(62), None);
    complete(&mut inspector);
    let layout = inspector.layout().unwrap();
    for reported in [false, true] {
        let mut scratch = [0; 4];
        let mut reader = Reader::new(layout, CURRENT, Padding::Reject, limits(), &mut scratch).unwrap();
        let mut out = [Sample::Signed(99); 6];
        let mut reports = [ChannelReport::default(); 2];
        let prefix = window(CURRENT, 54, &FILE[54..61]);
        let first =
            if reported { reader.read_with_report(prefix, false, &mut out, &mut reports) } else { reader.read(prefix, false, &mut out) }.unwrap();
        assert_eq!(first.consumed, 7);
        assert_eq!(first.produced_frames, 1);
        assert_eq!(first.next_frame, 1);
        assert_eq!(first.need.unwrap().offset, 61);
        let start = first.produced_frames * usize::from(layout.channels);
        assert_eq!(out[start..], [Sample::Signed(99); 4]);

        reports[0].observe_source(17, f64::INFINITY);
        reports[1].observe_source(18, -2.5);
        let saved_reports = reports;
        let saved_out = out;
        let usage = reader.usage();
        let progress = reader.progress();
        for frame in [0, u32::MAX] {
            assert!(matches!(reader.seek(OTHER, frame), Err(Error::Stale)));
            assert_eq!(reader.usage(), usage);
            assert_eq!(reader.progress(), progress);
        }
        for (at, bytes, slots, channels) in
            [(61, &[0x33][..], 4, 2), (61, &[][..], 4, 2), (0, &FILE[..], 4, 2), (61, &FILE[61..], 1, 2), (61, &FILE[61..], 4, 1)]
        {
            let stale = window(OTHER, at, bytes);
            let dst = &mut out[start..start + slots];
            let result = if reported { reader.read_with_report(stale, true, dst, &mut reports[..channels]) } else { reader.read(stale, true, dst) };
            assert!(matches!(result, Err(ReadError::Input(Error::Stale))));
            assert_eq!(reader.usage(), usage);
            assert_eq!(reader.progress(), progress);
            assert_eq!(out, saved_out);
            assert_eq!(reports, saved_reports);
        }

        let suffix = window(CURRENT, 61, &FILE[61..]);
        let last = if reported {
            reader.read_with_report(suffix, true, &mut out[start..], &mut reports)
        } else {
            reader.read(suffix, true, &mut out[start..])
        }
        .unwrap();
        assert_eq!(last.consumed, 1);
        assert_eq!(last.produced_frames, 1);
        assert_eq!(last.next_frame, 2);
        assert!(last.need.is_none());
        assert_eq!(out, [-32768, 32767, 0x1234, -2, 99, 99].map(Sample::Signed));
        if reported {
            for report in reports {
                assert_eq!(report.examined, 1);
                assert_eq!(report.source_nonfinite, 0);
                assert_eq!(report.finite_over_one, 0);
            }
        }
        assert_eq!(reader.seek(CURRENT, 0).unwrap().next_frame, 0);
    }
}
#[test]
fn low_bits_and_zero_distinguish_revisions_at_frame_boundaries() {
    for (bound, stale) in [(CURRENT, Revision(8)), (CURRENT, Revision(0)), (Revision(0), CURRENT)] {
        let mut inspector = Inspector::new(bound, SizeMode::Strict, limits(), Some(62), None);
        let usage = inspector.usage();
        let initial = inspector.need();
        assert!(matches!(inspector.feed(window(stale, 0, FILE), true), Err(Error::Stale)));
        assert_eq!(inspector.usage(), usage);
        assert_eq!(inspector.need(), initial);
        while let Some(need) = inspector.need() {
            let tail = &FILE[usize::try_from(need.offset).unwrap()..];
            inspector.feed(window(bound, need.offset, tail), true).unwrap();
        }
        let layout = inspector.layout().unwrap();
        assert_eq!(layout.revision(), bound);
        let mut scratch = [0; 4];
        assert!(matches!(Reader::new(layout, stale, Padding::Reject, limits(), &mut scratch), Err(Error::Stale)));
        for reported in [false, true] {
            let mut reader = Reader::new(layout, bound, Padding::Reject, limits(), &mut scratch).unwrap();
            let mut reports = [ChannelReport::default(); 2];
            reports[0].observe_source(5, 3.0);
            reports[1].observe_source(6, f64::INFINITY);
            let mut out = [Sample::Signed(99); 2];
            for (at, bytes, expected, next) in [(54, &FILE[54..58], [-32768, 32767], 1), (58, &FILE[58..62], [0x1234, -2], 2)] {
                let eof = next == 2;
                let progress = reader.progress();
                let usage = reader.usage();
                let saved_out = out;
                let saved_reports = reports;
                assert!(matches!(reader.seek(stale, next), Err(Error::Stale)));
                assert_eq!(reader.progress(), progress);
                assert_eq!(reader.usage(), usage);
                let wrong = window(stale, at, bytes);
                let result = if reported { reader.read_with_report(wrong, eof, &mut out, &mut reports) } else { reader.read(wrong, eof, &mut out) };
                assert!(matches!(result, Err(ReadError::Input(Error::Stale))));
                assert_eq!(reader.progress(), progress);
                assert_eq!(reader.usage(), usage);
                assert_eq!(out, saved_out);
                assert_eq!(reports, saved_reports);

                let matching = window(bound, at, bytes);
                let done =
                    if reported { reader.read_with_report(matching, eof, &mut out, &mut reports) } else { reader.read(matching, eof, &mut out) }
                        .unwrap();
                assert_eq!(done.consumed, 4);
                assert_eq!(done.produced_frames, 1);
                assert_eq!(done.next_frame, next);
                assert_eq!(out, expected.map(Sample::Signed));
            }
            assert_eq!(reader.seek(bound, 0).unwrap().next_frame, 0);
        }
    }
}
