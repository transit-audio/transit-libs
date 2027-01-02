use std::num::NonZeroU32;

use transit_audio_file_aiff::{Error, Format, Inspector, Limits, Padding, Reader, Sample, Sink, SizeMode, WriteError, Writer};
use transit_audio_file_aiff::{Revision, Window};

fn limits() -> Limits {
    Limits {
        extent: 256,
        inspected: 256,
        skipped: 256,
        chunks: 8,
        metadata_bytes: 64,
        descriptors: 8,
        requests: 64,
        channels: 2,
        frames: 64,
        block_bytes: 256,
        scratch: 128,
        work: 1024,
    }
}

fn inspect(bytes: &[u8]) -> Result<Inspector<'static>, Error> {
    let mut inspector = Inspector::new(Revision(1), SizeMode::Strict, limits(), Some(bytes.len() as u64), None);
    let mut at = 0;
    while let Some(need) = inspector.feed(Window { revision: Revision(1), at, bytes: &bytes[at as usize..] }, true)?.need {
        assert!(need.offset > at);
        at = need.offset;
    }
    Ok(inspector)
}

// 48 kHz, three stereo frames, no offset or alignment bytes.
const STEREO: &[u8] = b"FORM\0\0\0\x3aAIFFCOMM\0\0\0\x12\0\x02\0\0\0\x03\0\x10\
    \x40\x0e\xbb\x80\0\0\0\0\0\0SSND\0\0\0\x14\0\0\0\0\0\0\0\0\
    \x80\x01\x12\x34\xfe\xdc\x7f\xff\x23\x45\x81\x02";
const WORDS: [Sample; 6] =
    [Sample::Signed(-32767), Sample::Signed(0x1234), Sample::Signed(-292), Sample::Signed(32767), Sample::Signed(0x2345), Sample::Signed(-32510)];

#[test]
fn refused_seek_preserves_staged_stereo_frame() {
    let inspector = inspect(STEREO).unwrap();
    let layout = inspector.layout().unwrap();
    for target in [4, 3] {
        let mut budget = limits();
        budget.skipped = 4;
        let mut scratch = [0; 4];
        let mut reader = Reader::new(layout, Revision(1), Padding::Reject, budget, &mut scratch).unwrap();
        let mut out = [Sample::Signed(99); 6];
        let start = reader.usage();
        let partial = reader.read(Window { revision: Revision(1), at: 54, bytes: &STEREO[54..57] }, false, &mut out).unwrap();
        assert_eq!((partial.consumed, partial.produced_frames), (3, 0));
        assert_eq!(out, [Sample::Signed(99); 6]);
        let staged = reader.usage();
        assert_eq!(staged.inspected - start.inspected, 3);
        assert_eq!(staged.work - start.work, 4);

        let failure = reader.seek(Revision(1), target).unwrap_err();
        if target == 3 {
            assert!(matches!(failure, Error::Limit { resource: "skipped", limit: 4, used: 0, required: 9 }));
        } else {
            assert!(matches!(failure, Error::Shape));
        }
        let position = reader.progress();
        assert_eq!(position.next_frame, 0);
        assert_eq!(position.need.unwrap().offset, 57);
        assert_eq!(reader.usage().skipped, staged.skipped);
        assert_eq!(reader.usage().inspected, staged.inspected);

        let resumed = reader.usage();
        let end = reader.read(Window { revision: Revision(1), at: 57, bytes: &STEREO[57..] }, true, &mut out).unwrap();
        assert_eq!((end.consumed, end.next_frame), (9, 3));
        assert_eq!(out, WORDS);
        assert_eq!(reader.usage().inspected - resumed.inspected, 9);
        assert_eq!(reader.usage().work - resumed.work, 10);

        let replay = reader.seek(Revision(1), 2).unwrap();
        assert_eq!(replay.need.unwrap().offset, 62);
        assert_eq!(reader.usage().skipped - staged.skipped, 4);
        out.fill(Sample::Signed(99));
        reader.read(Window { revision: Revision(1), at: 62, bytes: &STEREO[62..] }, true, &mut out).unwrap();
        assert_eq!(&out[..2], &WORDS[4..]);
        assert_eq!(&out[2..], &[Sample::Signed(99); 4]);
    }
}

#[test]
fn successful_seek_discards_staged_bytes() {
    let inspector = inspect(STEREO).unwrap();
    let mut scratch = [0; 4];
    let mut reader = Reader::new(inspector.layout().unwrap(), Revision(1), Padding::Reject, limits(), &mut scratch).unwrap();
    let mut out = [Sample::Signed(0); 4];
    reader.read(Window { revision: Revision(1), at: 54, bytes: &STEREO[54..57] }, false, &mut out).unwrap();
    assert_eq!(reader.seek(Revision(1), 1).unwrap().need.unwrap().offset, 58);
    let end = reader.read(Window { revision: Revision(1), at: 58, bytes: &STEREO[58..] }, true, &mut out).unwrap();
    assert_eq!((end.consumed, end.next_frame), (8, 3));
    assert_eq!(out, WORDS[2..]);
    assert_eq!(reader.usage().inspected, 11);
}

#[derive(Clone, Copy, Debug)]
enum Fault {
    Refuse,
    Short,
    LostAck,
}

#[derive(Default)]
struct Destination {
    fault: Option<(usize, Fault)>,
    calls: Vec<(u64, usize)>,
    bytes: Vec<u8>,
}

impl Sink for Destination {
    type Failure = ();

    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, ()> {
        let index = self.calls.len();
        self.calls.push((offset, bytes.len()));
        let fault = self.fault.filter(|&(at, _)| at == index).map(|x| x.1);
        let stored = match fault {
            Some(Fault::Refuse) => return Err(()),
            Some(Fault::Short) => bytes.len() - 1,
            _ => bytes.len(),
        };
        let start = usize::try_from(offset).unwrap();
        let end = start + stored;
        self.bytes.resize(self.bytes.len().max(end), 0);
        self.bytes[start..end].copy_from_slice(&bytes[..stored]);
        if matches!(fault, Some(Fault::LostAck)) {
            return Err(());
        }
        Ok(stored)
    }
}

const MONO: [Sample; 3] = [Sample::Signed(-123456), Sample::Signed(234567), Sample::Signed(-345678)];

fn writer(sink: Destination) -> Writer<Destination> {
    Writer::new(sink, Format::Aiff24, 1, NonZeroU32::new(48000).unwrap(), SizeMode::Strict, limits())
}

fn reopen(bytes: &[u8]) -> Option<u32> {
    let inspector = inspect(bytes).ok()?;
    let layout = inspector.layout()?;
    let frames = layout.duration().0;
    if frames != 0 {
        let mut scratch = [0; 3];
        let mut reader = Reader::new(layout, Revision(1), Padding::Reject, limits(), &mut scratch).unwrap();
        let mut out = [Sample::Signed(0); 3];
        let end = reader.read(Window { revision: Revision(1), at: 54, bytes: &bytes[54..] }, true, &mut out).unwrap();
        assert_eq!(end.next_frame, frames);
        assert_eq!(out[..frames as usize], MONO[..frames as usize]);
    }
    Some(frames)
}

#[test]
fn rejected_sample_still_allows_finishing_the_prefix() {
    let mut export = writer(Destination::default());
    export.begin().unwrap();
    export.append(1, 1, &MONO[..1], &mut [0; 3]).unwrap();
    let before = export.usage();
    let bad = [Sample::Signed(1 << 23), MONO[2]];
    assert!(matches!(export.append(1, 2, &bad, &mut [0; 6]), Err(WriteError::OutOfWidth(_))));
    assert_eq!(export.accepted(), 1);
    assert_eq!(export.usage().work - before.work, 7);
    assert_eq!(export.usage().inspected - before.inspected, 6);
    assert_eq!(export.finish_prefix().unwrap().size.frames, 1);
    let sink = export.into_inner();
    assert_eq!(sink.bytes.len(), 58);
    assert_eq!(reopen(&sink.bytes), Some(1));
}

fn write_all(export: &mut Writer<Destination>) -> Result<(), WriteError<()>> {
    export.begin()?;
    export.append(1, 1, &MONO[..1], &mut [0; 3])?;
    export.append(1, 2, &MONO[1..], &mut [0; 6])?;
    export.finish()?;
    Ok(())
}

#[test]
fn sink_failure_closes_export_even_when_the_file_reopens() {
    let mut control = writer(Destination::default());
    write_all(&mut control).unwrap();
    let complete = control.into_inner();
    assert_eq!(reopen(&complete.bytes), Some(3));
    assert_eq!(&complete.calls[..3], &[(0, 54), (54, 3), (57, 6)]);
    assert_eq!(complete.calls.len(), 7);
    for patch in [(63, 1), (4, 4), (22, 4), (42, 4)] {
        assert!(complete.calls[3..].contains(&patch));
    }

    for (index, &(offset, length)) in complete.calls.iter().enumerate() {
        for fault in [Fault::Refuse, Fault::Short, Fault::LostAck] {
            let mut export = writer(Destination { fault: Some((index, fault)), ..Destination::default() });
            let error = write_all(&mut export).unwrap_err();
            match fault {
                Fault::Short => assert!(matches!(
                    error,
                    WriteError::Short { offset: at, expected, actual }
                        if at == offset && expected == length && actual + 1 == length
                )),
                _ => assert!(matches!(error, WriteError::Io { offset: at, .. } if at == offset)),
            }
            let prefix = match index {
                0 | 1 => 0,
                2 => 1,
                _ => 3,
            };
            assert_eq!(export.accepted(), prefix);
            assert!(matches!(export.append(1, 1, &MONO[..1], &mut [0; 3]), Err(WriteError::Input(Error::Closed))));
            assert!(matches!(export.finish(), Err(WriteError::Input(Error::Closed))));
            let sink = export.into_inner();
            assert_eq!(sink.calls, complete.calls[..=index]);
            let reopened = reopen(&sink.bytes);

            if index + 1 == complete.calls.len() && matches!(fault, Fault::LostAck) {
                assert_eq!(sink.bytes, complete.bytes);
                assert_eq!(reopened, Some(3));
            } else {
                assert_eq!(reopened, None, "write {index} at {offset}, {fault:?}");
            }
        }
    }
}
