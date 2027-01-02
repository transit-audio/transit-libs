#![no_std]

use transit_audio_file_wav::writer::*;

struct Output {
    data: [u8; 128],
    end: usize,
    fail_payload: bool,
}

impl Sink for Output {
    type Failure = ();

    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, ()> {
        if self.fail_payload && offset == 80 {
            return Err(());
        }
        let start = usize::try_from(offset).unwrap();
        let end = start + bytes.len();
        self.data[start..end].copy_from_slice(bytes);
        self.end = self.end.max(end);
        Ok(bytes.len())
    }
}

const OPEN: Limits =
    Limits { frames: u64::MAX, block_frames: u64::MAX, extent: u64::MAX, samples: u64::MAX, requests: u64::MAX, bytes: u64::MAX, work: u64::MAX };

const ONE: Planes<'static> = Planes::I16(&[&[0x1234]]);
const TWO: Planes<'static> = Planes::I16(&[&[2, 3]]);
const SCRATCH: Error<()> = Error::Refused(Refusal::Scratch);

fn started(encoding: Encoding, limits: Limits, fail_payload: bool) -> Writer<Output> {
    let sink = Output { data: [0; 128], end: 0, fail_payload };
    let format = Format { rate: 48_000, channels: 1, mask: None, encoding };
    let mut writer = Writer::new(sink, format, None, limits);
    writer.begin().unwrap();
    writer
}

#[test]
fn pcm24_rejects_first_positive_overflow() {
    let mut writer = started(Encoding::Pcm24, OPEN, false);
    assert_eq!(writer.append(Planes::I32(&[&[8_388_608]]), &mut [0; 3]), Err(Error::Refused(Refusal::Range { frame: 0, channel: 0 })));
    assert_eq!(writer.accepted(), 0);
    assert_eq!(writer.cost().samples, 1);
    assert_eq!(writer.into_inner().end, 104);
}

#[test]
fn float_preserves_smallest_positive_subnormal() {
    let mut writer = started(Encoding::Float32, OPEN, false);
    writer.append(Planes::F32(&[&[f32::from_bits(1)]]), &mut [0; 4]).unwrap();
    assert_eq!(writer.finish().unwrap().bytes, 120);
    assert_eq!(&writer.into_inner().data[116..120], &[1, 0, 0, 0]);
}

#[test]
fn oversized_scratch_does_not_extend_payload_or_charge() {
    let mut writer = started(Encoding::Pcm16, OPEN, false);
    writer.append(ONE, &mut [0xaa; 8]).unwrap();
    assert_eq!(writer.cost().bytes, 82);
    assert_eq!(writer.finish().unwrap().bytes, 82);
    let output = writer.into_inner();
    assert_eq!(output.end, 82);
    assert_eq!(&output.data[80..82], &[0x34, 0x12]);
}

#[test]
fn each_limit_holds_its_own_refusal_through_finish() {
    // One frame including both patches costs 94 bytes, four requests and one sample.
    for (limit, limits) in [
        (Limit::Frames, Limits { frames: 2, ..OPEN }),
        (Limit::BlockFrames, Limits { block_frames: 1, ..OPEN }),
        (Limit::Extent, Limits { extent: 84, ..OPEN }),
        (Limit::Samples, Limits { samples: 2, ..OPEN }),
        (Limit::Requests, Limits { requests: 4, ..OPEN }),
        (Limit::Bytes, Limits { bytes: 94, ..OPEN }),
        (Limit::Work, Limits { work: 99, ..OPEN }),
    ] {
        let mut writer = started(Encoding::Pcm16, limits, false);
        writer.append(ONE, &mut [0; 2]).unwrap();
        let cost = writer.cost();
        let error = Error::Refused(Refusal::Limit(limit));
        assert_eq!(writer.append(TWO, &mut [0; 4]), Err(error));
        assert_eq!(writer.finish(), Err(error));
        assert_eq!(writer.cost(), cost);
        assert_eq!(writer.finish_prefix().unwrap().size.frames, 1);
        assert_eq!(writer.into_inner().end, 82);
    }
}

#[test]
fn empty_prefix_retains_scratch_refusal_across_invalid_begin() {
    for repeat_begin in [false, true] {
        let mut writer = started(Encoding::Pcm16, OPEN, false);
        let cost = writer.cost();
        assert_eq!(writer.append(ONE, &mut []), Err(SCRATCH));
        if repeat_begin {
            assert_eq!(writer.begin(), Err(Error::State));
        }
        assert_eq!(writer.finish(), Err(SCRATCH));
        assert_eq!(writer.cost(), cost);
        assert_eq!(writer.into_inner().end, 80);
    }
}

#[test]
fn retry_one_frame_behind_cannot_replace_held_error() {
    let mut writer = started(Encoding::Pcm16, OPEN, false);
    writer.append(ONE, &mut [0; 2]).unwrap();
    assert_eq!(writer.append(ONE, &mut []), Err(SCRATCH));
    assert_eq!(writer.retry_append(0, ONE, &mut [0; 2]), Err(Error::Refused(Refusal::Retry)));
    assert_eq!(writer.accepted(), 1);
    assert_eq!(writer.finish(), Err(SCRATCH));
    writer.retry_append(1, ONE, &mut [0; 2]).unwrap();
    assert_eq!(writer.finish().unwrap().frames, 2);
}

#[test]
fn failed_payload_retry_permanently_poisoned() {
    let mut writer = started(Encoding::Pcm16, OPEN, true);
    assert_eq!(writer.append(ONE, &mut []), Err(SCRATCH));
    assert_eq!(writer.retry_append(0, ONE, &mut [0; 2]), Err(Error::Io { offset: 80, cause: () }));
    let cost = writer.cost();
    assert_eq!(cost.bytes, 82);
    assert_eq!(writer.accepted(), 0);
    assert_eq!(writer.retry_append(0, ONE, &mut [0; 2]), Err(Error::State));
    assert_eq!(writer.finish_prefix(), Err(Error::State));
    assert_eq!(writer.finish(), Err(Error::State));
    assert_eq!(writer.cost(), cost);
}
