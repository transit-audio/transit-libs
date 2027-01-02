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
        for (channels, frames, samples) in [(2, 0, &frame[..]), (2, 1, &[][..]), (1, 1, &frame[..1]), (0, 1, &frame[..1])] {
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
            let alias = writer.accepted() + 65_536;
            assert!(matches!(writer.retry_append(alias, 2, 1, &frame, &mut [0; 6]), Err(Failure::Retry)));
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

fn generous() -> Limits {
    Limits {
        extent: u64::MAX,
        inspected: u64::MAX,
        skipped: 0,
        chunks: 3,
        metadata_bytes: 0,
        descriptors: 0,
        requests: 0,
        channels: 8,
        frames: u64::MAX,
        block_bytes: u64::MAX,
        scratch: u64::MAX,
        work: u64::MAX,
    }
}

fn configured(format: Format, channels: u16, mode: SizeMode, limits: Limits) -> (Writer<Disk>, Rc<Cell<usize>>) {
    let calls = Rc::new(Cell::new(0));
    let disk = Disk { calls: calls.clone(), bytes: Vec::new(), fault: None };
    (Writer::new(disk, format, channels, NonZeroU32::new(48_000).unwrap(), mode, limits), calls)
}

fn still_held(writer: &mut Writer<Disk>, channels: u16, calls: &Cell<usize>, cause: &str) {
    let before = calls.get();
    let usage = writer.usage();
    writer.begin().unwrap_err();
    let mut scratch = [0; 32];
    let frame: Vec<_> = (0..channels).map(|_| Sample::Signed(3)).collect();
    let blocked = writer.append(channels, 1, &frame, &mut scratch).unwrap_err();
    assert_eq!(format!("{blocked:?}"), cause);
    assert_eq!(format!("{:?}", writer.finish().unwrap_err()), cause);
    assert_eq!(writer.accepted(), 2);
    assert_eq!(calls.get(), before);
    assert_eq!(writer.usage(), usage);
}

#[derive(Clone, Copy)]
enum Invalid {
    ShortSlice,
    LongSlice,
    WrongChannels,
    Scratch,
    SampleType,
    Double,
    Value(i32),
    Nonfinite(u32),
}

fn submission(format: Format, channels: u16, frames: u32, bad: Invalid, retry: bool) {
    use Invalid::*;
    let (width, float) = match format {
        Format::Aiff16 => (2, false),
        Format::Aiff24 => (3, false),
        Format::Aiff32 => (4, false),
        Format::AifcFloat32 => (4, true),
    };
    let (mut writer, calls) = configured(format, channels, SizeMode::Strict, generous());
    writer.begin().unwrap();
    let stride = usize::from(channels);
    let mut audio = Vec::new();
    let samples: Vec<_> = (0..(frames as usize + 2) * stride)
        .map(|i| {
            let x = -(i as i32 + 1);
            if float {
                let word = 0xbf80_0000 + i as u32;
                audio.extend(word.to_be_bytes());
                Sample::Float32(word)
            } else {
                audio.extend(&x.to_be_bytes()[4 - width..]);
                Sample::Signed(x)
            }
        })
        .collect();
    let (first, tail) = samples.split_at(2 * stride);
    let mut scratch = vec![0; audio.len()];
    writer.append(channels, 2, first, &mut scratch).unwrap();
    let before = calls.get();
    let mut invalid: Vec<_> = tail
        .iter()
        .map(|sample| match *sample {
            Sample::Signed(x) => Sample::Signed(x),
            Sample::Float32(x) => Sample::Float32(x),
            Sample::Float64(_) => unreachable!(),
        })
        .collect();
    let mut count = channels;
    let mut space = scratch.len();
    let last = invalid.last_mut().unwrap();
    match bad {
        ShortSlice => {
            invalid.pop();
        }
        LongSlice => invalid.push(if float { Sample::Float32(0) } else { Sample::Signed(0) }),
        WrongChannels => count = if channels == 8 { 1 } else { channels + 1 },
        Scratch => space = tail.len() * width - 1,
        SampleType => *last = if float { Sample::Signed(0) } else { Sample::Float32(0) },
        Double => *last = Sample::Float64(0),
        Value(x) => *last = Sample::Signed(x),
        Nonfinite(x) => *last = Sample::Float32(x),
    }
    let first_error = if retry { Some(writer.append(channels, 1, &[], &mut scratch).unwrap_err()) } else { None };
    let error = if retry {
        writer.retry_append(2, count, frames, &invalid, &mut scratch[..space])
    } else {
        writer.append(count, frames, &invalid, &mut scratch[..space])
    }
    .unwrap_err();
    match &error {
        Failure::OutOfWidth(at) => {
            assert!(matches!(bad, Value(_) | SampleType | Double));
            assert_eq!(at.channel, channels - 1);
        }
        Failure::Nonfinite(at) => {
            assert!(matches!(bad, Nonfinite(_) | SampleType | Double));
            assert_eq!(at.channel, channels - 1);
        }
        Failure::Input(input) => match input {
            Error::Shape | Error::Capacity { .. } => assert!(!matches!(bad, Value(_) | Nonfinite(_))),
            Error::Limit { .. }
            | Error::Stale
            | Error::Arithmetic
            | Error::Closed
            | Error::UnsignedRequired { .. }
            | Error::Malformed { .. }
            | Error::UnsupportedVersion(_)
            | Error::UnsupportedEncoding(_)
            | Error::SubnormalRate
            | Error::Truncated(_)
            | Error::WrongOffset { .. } => panic!("{input:?}"),
        },
        Failure::Io { .. } | Failure::Short { .. } | Failure::Retry | Failure::Fit(_) => panic!("{error:?}"),
    }
    let cause = format!("{:?}", first_error.unwrap_or(error));
    assert_eq!(calls.get(), before);
    still_held(&mut writer, channels, &calls, &cause);
    // A sample index is not a frame index for multichannel output.
    let wrong = 2 * u32::from(channels).max(2);
    assert!(matches!(writer.retry_append(wrong, channels, frames, tail, &mut scratch), Err(Failure::Retry)));
    still_held(&mut writer, channels, &calls, &cause);
    let (one, rest) = tail.split_at(stride);
    writer.retry_append(2, channels, 1, one, &mut scratch).unwrap();
    assert_eq!(writer.accepted(), 3);
    writer.append(channels, frames - 1, rest, &mut scratch).unwrap();
    let size = writer.finish().unwrap();
    let bytes = writer.into_inner().bytes;
    assert_eq!(size.frames, frames + 2);
    assert_eq!(size.bytes, bytes.len() as u64);
    let start = if float { 72 } else { 54 };
    assert_eq!(&bytes[start - 16..start - 12], b"SSND");
    assert_eq!(&bytes[start - 12..start - 8], &(8 + audio.len() as u32).to_be_bytes());
    if audio.len() % 2 == 1 {
        audio.push(0);
    }
    assert_eq!(&bytes[start..], audio);
}

#[test]
fn variable_blocks_are_atomic_across_encodings() {
    use Invalid::*;
    for channels in 1..=8 {
        for frames in [2, 3, 7] {
            for retry in [false, true] {
                for bad in [ShortSlice, LongSlice, WrongChannels, Scratch, SampleType, Double] {
                    for format in [Format::Aiff16, Format::Aiff24, Format::Aiff32, Format::AifcFloat32] {
                        submission(format, channels, frames, bad, retry);
                    }
                }
                for x in [-32_769, 32_768] {
                    submission(Format::Aiff16, channels, frames, Value(x), retry);
                }
                for x in [-8_388_609, 8_388_608] {
                    submission(Format::Aiff24, channels, frames, Value(x), retry);
                }
                for x in [0x7fc0_0001, 0x7f80_0000, 0xff80_0000] {
                    submission(Format::AifcFloat32, channels, frames, Nonfinite(x), retry);
                }
            }
        }
    }
}

#[test]
fn resource_refusals_preserve_the_reserved_prefix() {
    let (mut probe, _) = configured(Format::Aiff24, 2, SizeMode::Strict, generous());
    probe.begin().unwrap();
    // Two accepted frames followed by sixteen more would need 108 payload
    // bytes, two steps and thirteen units for patching. Deny one unit.
    let work = probe.usage().work + 108 + 2 + 13 - 1;
    let samples: Vec<_> = (0..16).flat_map(|_| pair(123)).collect();
    for limits in [
        Limits { extent: 161, ..generous() },
        Limits { inspected: 107, ..generous() },
        Limits { frames: 17, ..generous() },
        Limits { block_bytes: 95, ..generous() },
        Limits { scratch: 95, ..generous() },
        Limits { work, ..generous() },
    ] {
        for retry in [false, true] {
            let (mut writer, calls) = configured(Format::Aiff24, 2, SizeMode::Strict, limits);
            writer.begin().unwrap();
            let mut scratch = [0; 96];
            writer.append(2, 2, &samples[..4], &mut scratch).unwrap();
            let before = calls.get();
            let first = if retry { Some(writer.append(2, 1, &[], &mut scratch).unwrap_err()) } else { None };
            let usage = writer.usage();
            let denied = writer.fit(16).unwrap_err();
            assert_eq!(writer.usage(), usage);
            let error =
                if retry { writer.retry_append(2, 2, 16, &samples, &mut scratch) } else { writer.append(2, 16, &samples, &mut scratch) }.unwrap_err();
            assert_eq!(format!("{error:?}"), format!("Fit({denied:?})"));
            assert_eq!(calls.get(), before);
            assert_eq!(writer.usage().inspected, 12);
            let cause = format!("{:?}", first.unwrap_or(error));
            still_held(&mut writer, 2, &calls, &cause);
            let size = writer.finish_prefix().unwrap().size;
            Model { audio: vec![123; 2], ..Model::default() }.check_file(size, writer.into_inner());
        }
    }
}

#[test]
fn admission_and_sparse_format_boundaries() {
    use transit_audio_file_aiff::FitError;
    for limits in [
        Limits { channels: 1, ..generous() },
        Limits { chunks: 1, ..generous() },
        Limits { extent: 53, ..generous() },
        Limits { work: 12, ..generous() },
    ] {
        let (mut writer, calls) = configured(Format::Aiff16, 2, SizeMode::Strict, limits);
        writer.begin().unwrap_err();
        assert_eq!(calls.get(), 0);
        assert_eq!(writer.accepted(), 0);
    }
    for (mode, ceiling) in [(SizeMode::Strict, i32::MAX as u64), (SizeMode::Unsigned, u32::MAX as u64)] {
        let (mut writer, calls) = configured(Format::Aiff16, 1, mode, generous());
        writer.begin().unwrap();
        let two = pair(5);
        writer.append(1, 2, &two, &mut [0; 4]).unwrap();
        let cause = writer.append(1, 1, &[], &mut []).unwrap_err();
        let before = calls.get();
        let usage = writer.usage();
        let fits = (ceiling - 46) / 2 - 2;
        assert_eq!(writer.fit(fits).unwrap().bytes, 58 + 2 * fits);
        for (additional, reason) in
            [(fits + 1, FitError::FormLength), ((ceiling - 8) / 2 - 1, FitError::SoundLength), (u32::MAX as u64, FitError::FrameCount)]
        {
            let denied = writer.fit(additional).unwrap_err();
            match denied {
                FitError::FrameCount | FitError::SoundLength | FitError::FormLength => assert_eq!(format!("{denied:?}"), format!("{reason:?}")),
                FitError::Policy(error) => panic!("{error:?}"),
            }
            still_held(&mut writer, 1, &calls, &format!("{cause:?}"));
        }
        assert_eq!(calls.get(), before);
        assert_eq!(writer.usage(), usage);
    }
}

#[test]
fn only_open_writers_can_hold_or_recover() {
    for prefix in [false, true] {
        let (mut writer, calls) = configured(Format::Aiff24, 2, SizeMode::Strict, generous());
        let frame = pair(42);
        let mut scratch = [0; 6];
        writer.append(2, 1, &frame, &mut scratch).unwrap_err();
        writer.retry_append(0, 2, 1, &frame, &mut scratch).unwrap_err();
        writer.finish().unwrap_err();
        writer.finish_prefix().unwrap_err();
        assert_eq!(calls.get(), 0);
        writer.begin().unwrap();
        writer.begin().unwrap_err();
        writer.append(2, 1, &frame, &mut scratch).unwrap();
        let size = if prefix {
            writer.append(2, 1, &[], &mut scratch).unwrap_err();
            writer.finish_prefix().unwrap().size
        } else {
            writer.finish().unwrap()
        };
        let writes = calls.get();
        let usage = writer.usage();
        writer.fit(1).unwrap_err();
        writer.begin().unwrap_err();
        writer.append(2, 1, &frame, &mut scratch).unwrap_err();
        writer.retry_append(1, 2, 1, &frame, &mut scratch).unwrap_err();
        writer.finish().unwrap_err();
        writer.finish_prefix().unwrap_err();
        assert_eq!(writer.accepted(), 1);
        assert_eq!(writer.usage(), usage);
        assert_eq!(calls.get(), writes);
        Model { audio: vec![42], ..Model::default() }.check_file(size, writer.into_inner());
    }
}

#[test]
fn finish_pads_then_patches_frame_count_sound_and_form_in_order() {
    struct Log(Vec<(u64, Vec<u8>)>);

    impl Sink for Log {
        type Failure = ();

        fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, ()> {
            self.0.push((offset, bytes.to_vec()));
            Ok(bytes.len())
        }
    }

    for prefix in [false, true] {
        for frames in [1u32, 2] {
            let mut writer = Writer::new(Log(Vec::new()), Format::Aiff24, 1, NonZeroU32::new(48_000).unwrap(), SizeMode::Strict, generous());
            writer.begin().unwrap();
            writer.append(1, frames, &pair(5)[..frames as usize], &mut [0; 6]).unwrap();
            if prefix {
                writer.append(1, 1, &[], &mut []).unwrap_err();
                writer.finish_prefix().unwrap();
            } else {
                writer.finish().unwrap();
            }
            let writes = writer.into_inner().0;
            let payload = writes.iter().position(|(offset, _)| *offset == 54).unwrap();
            let mut patches = Vec::new();
            if frames == 1 {
                patches.push((57, vec![0]));
            }
            patches.push((22, frames.to_be_bytes().to_vec()));
            patches.push((42, (8 + 3 * frames).to_be_bytes().to_vec()));
            patches.push((4, (46 + 3 * frames + frames % 2).to_be_bytes().to_vec()));
            assert_eq!(&writes[payload + 1..], patches);
        }
    }
}
