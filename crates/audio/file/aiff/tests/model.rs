//! Synthetic recovery traces for ADR 0034 and AIFF decisions 0003 and 0006.
use std::{cell::Cell, num::NonZeroU32, rc::Rc};
use transit_audio_file_aiff::{Error, Format, Limits, Sample, Sink, Size, SizeMode, WriteError, Writer};

type Failure = WriteError<u8>;

#[derive(Clone, Copy)]
enum Fault {
    Short,
    Io,
    Patch,
}

struct Disk {
    calls: Rc<Cell<usize>>,
    bytes: Vec<u8>,
    fault: Option<Fault>,
}

impl Sink for Disk {
    type Failure = u8;

    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, u8> {
        self.calls.set(self.calls.get() + 1);
        let n = match (offset, self.fault) {
            (60, Some(Fault::Short)) => 2,
            (60, Some(Fault::Io)) => return Err(17),
            (4, Some(Fault::Patch)) if self.bytes.len() >= 60 => return Err(23),
            _ => bytes.len(),
        };
        let start = offset as usize;
        let end = start + n;
        self.bytes.resize(end.max(self.bytes.len()), 0);
        self.bytes[start..end].copy_from_slice(&bytes[..n]);
        Ok(n)
    }
}

fn open(fault: Option<Fault>) -> (Writer<Disk>, Rc<Cell<usize>>) {
    let calls = Rc::new(Cell::new(0));
    let disk = Disk { calls: calls.clone(), bytes: Vec::new(), fault };
    let limits = Limits {
        extent: 512,
        inspected: 48,
        skipped: 0,
        chunks: 2,
        metadata_bytes: 0,
        descriptors: 0,
        requests: 0,
        channels: 2,
        frames: 64,
        block_bytes: 72,
        scratch: 72,
        work: 512,
    };
    let mut writer = Writer::new(disk, Format::Aiff24, 2, NonZeroU32::new(48_000).unwrap(), SizeMode::Strict, limits);
    writer.begin().unwrap();
    (writer, calls)
}

fn pair(x: i32) -> [Sample; 2] {
    [Sample::Signed(x), Sample::Signed(-x)]
}

#[test]
fn either_indication_of_audio_blocks_immediate_finish() {
    let frame = pair(123);
    for retry in [false, true] {
        for (channels, frames, samples) in [(2, 0, &frame[..]), (2, 1, &[][..]), (1, 1, &frame[..1])] {
            let (mut writer, calls) = open(None);
            writer.append(2, 1, &frame, &mut [0; 6]).unwrap();
            let before = calls.get();
            let refused = if retry {
                writer.retry_append(1, channels, frames, samples, &mut [0; 6])
            } else {
                writer.append(channels, frames, samples, &mut [0; 6])
            };
            let cause = refused.unwrap_err();
            assert_eq!(format!("{:?}", writer.finish().unwrap_err()), format!("{cause:?}"));
            assert_eq!(writer.accepted(), 1);
            assert_eq!(calls.get(), before);
        }
    }
}

#[derive(Default)]
struct Model {
    audio: Vec<i32>,
    held: Option<String>,
    inspected: u64,
}

impl Model {
    fn offset(&self) -> u32 {
        self.audio.len() as u32
    }

    fn check_file(self, size: Size, disk: Disk) {
        let n = self.offset();
        let mut expected = b"FORM".to_vec();
        expected.extend((46 + n * 6).to_be_bytes());
        expected.extend(b"AIFFCOMM");
        expected.extend(18u32.to_be_bytes());
        expected.extend(2u16.to_be_bytes());
        expected.extend(n.to_be_bytes());
        expected.extend(24u16.to_be_bytes());
        // 48000 = 0xbb80 * 2^0, normalized with exponent 15.
        expected.extend([0x40, 0x0e, 0xbb, 0x80, 0, 0, 0, 0, 0, 0]);
        expected.extend(b"SSND");
        expected.extend((8 + 6 * n).to_be_bytes());
        expected.extend([0; 8]);
        for x in self.audio {
            for sample in [x, -x] {
                expected.extend(&sample.to_be_bytes()[1..]);
            }
        }
        assert_eq!(size.frames, n);
        assert_eq!(size.bytes, expected.len() as u64);
        assert!(!size.unsigned_required);
        assert_eq!(disk.bytes, expected);
    }
}

#[derive(Clone, Copy, Debug)]
enum Block {
    Good,
    Empty,
    Missing,
    Extra,
    Mono,
    SmallScratch,
    Wide,
}

fn trace(seed: u32, prefix: bool) {
    use Block::*;
    let (mut writer, calls) = open(None);
    let mut model = Model::default();
    let mut state = seed;
    for step in 0..32 {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let block = [Good, Good, Good, Empty, Missing, Extra, Mono, SmallScratch, Wide][(state >> 16) as usize % 9];
        let offset = model.offset();
        let retry = match state >> 29 {
            0 if offset > 0 && state & 1 == 0 => Some(offset - 1),
            0 => Some(offset + 1),
            1..=3 => Some(offset),
            _ => None,
        };
        let x = (state & 0x7f_ffff) as i32;
        let valid = pair(x);
        let wide = [Sample::Signed(x), Sample::Signed(8_388_608)];
        let (channels, frames, samples, space) = match block {
            Good => (2, 1, &valid[..], 6),
            Empty => (2, 0, &[][..], 6),
            Missing => (2, 1, &[][..], 6),
            Extra => (2, 0, &valid[..], 6),
            Mono => (1, 1, &valid[..1], 6),
            SmallScratch => (2, 1, &valid[..], 5),
            Wide => (2, 1, &wide[..], 6),
        };
        let before = calls.get();
        let usage = writer.usage();
        let room = model.inspected < 48;
        assert_eq!(writer.fit(1).is_ok(), room);
        assert_eq!(writer.usage(), usage);
        let scratch = &mut [0; 6][..space];
        let result = match retry {
            Some(at) => writer.retry_append(at, channels, frames, samples, scratch),
            None => writer.append(channels, frames, samples, scratch),
        };
        let blocked = retry.is_none() && model.held.is_some();
        let mistaken = retry.is_some() && (model.held.is_none() || retry != Some(offset));
        let admitted = !blocked && !mistaken && room && matches!(block, Good | Wide);
        if admitted {
            model.inspected += 6;
        }
        if admitted && matches!(block, Good) {
            result.unwrap();
            model.audio.push(x);
            model.held = None;
            assert_eq!(calls.get(), before + 1);
        } else {
            let error = result.unwrap_err();
            let diagnostic = format!("{error:?}");
            if blocked {
                assert_eq!(Some(&diagnostic), model.held.as_ref());
                assert_eq!(writer.usage(), usage);
            } else if mistaken {
                assert!(matches!(error, Failure::Retry));
            } else if admitted {
                assert!(matches!(error, Failure::OutOfWidth(at) if at.channel == 1));
            } else if room {
                assert!(matches!(error, Failure::Input(_)));
            }
            if !matches!(block, Empty) {
                model.held.get_or_insert(diagnostic);
            }
            assert_eq!(calls.get(), before);
        }
        assert_eq!(writer.accepted(), model.offset(), "{seed} {step} {block:?}");
        assert_eq!(writer.usage().inspected, model.inspected);
        if let Some(cause) = &model.held {
            let usage = writer.usage();
            assert_eq!(&format!("{:?}", writer.finish().unwrap_err()), cause);
            assert_eq!(writer.usage(), usage);
            assert_eq!(writer.accepted(), offset);
            assert_eq!(calls.get(), before);
        }
    }
    let size = if prefix || model.held.is_some() { writer.finish_prefix().unwrap().size } else { writer.finish().unwrap() };
    model.check_file(size, writer.into_inner());
}

#[test]
fn generated_recovery() {
    for seed in 1..=256 {
        trace(seed, seed % 2 == 0);
    }
}

#[test]
fn failed_retry_permanently_closes_both_finish_paths() {
    for fault in [Fault::Short, Fault::Io] {
        let (mut writer, calls) = open(Some(fault));
        let frame = pair(42);
        writer.append(2, 1, &frame, &mut [0; 6]).unwrap();
        writer.append(2, 1, &frame, &mut []).unwrap_err();
        let failure = writer.retry_append(1, 2, 1, &frame, &mut [0; 6]).unwrap_err();
        match fault {
            Fault::Short => assert!(matches!(failure, Failure::Short { offset: 60, expected: 6, actual: 2 })),
            Fault::Io => assert!(matches!(failure, Failure::Io { offset: 60, cause: 17 })),
            Fault::Patch => unreachable!(),
        }
        let before = calls.get();
        for result in [
            writer.finish_prefix().map(|_| ()),
            writer.retry_append(1, 2, 1, &frame, &mut [0; 6]),
            writer.append(2, 1, &frame, &mut [0; 6]),
            writer.finish().map(|_| ()),
        ] {
            assert!(matches!(result, Err(Failure::Input(Error::Closed))));
            assert_eq!(writer.accepted(), 1);
            assert_eq!(calls.get(), before);
        }
    }
}

#[test]
fn failed_patch_is_terminal_even_when_salvaging_a_held_prefix() {
    for prefix in [false, true] {
        let (mut writer, calls) = open(Some(Fault::Patch));
        let frame = pair(55);
        writer.append(2, 1, &frame, &mut [0; 6]).unwrap();
        let error = if prefix {
            writer.append(2, 1, &frame, &mut []).unwrap_err();
            writer.finish_prefix().unwrap_err()
        } else {
            writer.finish().unwrap_err()
        };
        assert!(matches!(error, Failure::Io { offset: 4, cause: 23 }));
        let before = calls.get();
        writer.retry_append(1, 2, 1, &frame, &mut [0; 6]).unwrap_err();
        writer.finish().unwrap_err();
        writer.finish_prefix().unwrap_err();
        assert_eq!(writer.accepted(), 1);
        assert_eq!(calls.get(), before);
    }
}
