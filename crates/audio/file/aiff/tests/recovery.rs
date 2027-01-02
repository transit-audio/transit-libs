use std::num::NonZeroU32;
use transit_audio_file_aiff::{Format, Limits, Sample::Signed, Sink, SizeMode, WriteError, Writer};

struct Tape {
    bytes: Vec<u8>,
    short_pad: bool,
}

impl Sink for Tape {
    type Failure = ();

    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, ()> {
        if self.short_pad && offset == 57 {
            return Ok(0);
        }
        let start = usize::try_from(offset).unwrap();
        assert!(start <= self.bytes.len());
        let end = start + bytes.len();
        self.bytes.resize(self.bytes.len().max(end), 0);
        self.bytes[start..end].copy_from_slice(bytes);
        Ok(bytes.len())
    }
}

fn opened(inspected: u64, short_pad: bool) -> Writer<Tape> {
    let limits = Limits {
        extent: 256,
        inspected,
        skipped: 0,
        chunks: 2,
        metadata_bytes: 0,
        descriptors: 0,
        requests: 0,
        channels: 1,
        frames: 32,
        block_bytes: 96,
        scratch: 96,
        work: 512,
    };
    let mut w = Writer::new(Tape { bytes: Vec::new(), short_pad }, Format::Aiff24, 1, NonZeroU32::new(48_000).unwrap(), SizeMode::Strict, limits);
    w.begin().unwrap();
    w
}

// Compare the complete diagnostic, including the sample position.
fn failure<T: std::fmt::Debug>(result: Result<T, WriteError<()>>) -> String {
    format!("{:?}", result.unwrap_err())
}

#[test]
fn only_a_committed_retry_unlocks_the_remainder() {
    let mut w = opened(96, false);
    let buf = &mut [0; 6];
    let next = &[Signed(0x123456)];
    assert!(matches!(w.retry_append(0, 1, 1, next, buf), Err(WriteError::Retry)));
    w.append(1, 1, &[Signed(-2)], buf).unwrap();
    let before = w.usage();
    let _ = w.append(1, 2, &[Signed(1), Signed(1 << 23)], buf);
    let charged = w.usage();
    assert_ne!(before, charged);
    let cause = failure(w.finish());
    assert_eq!(failure(w.append(1, 1, next, buf)), cause);
    w.fit(1).unwrap();
    assert!(matches!(w.retry_append(0, 1, 1, next, buf), Err(WriteError::Retry)));
    assert_eq!(w.usage(), charged);
    assert_ne!(failure(w.retry_append(1, 1, 0, &[], buf)), cause);
    let before = w.usage();
    assert!(w.retry_append(1, 1, 1, &[Signed(i32::MIN)], buf).is_err());
    assert_ne!(w.usage(), before);
    assert_eq!(failure(w.finish()), cause);
    assert_eq!(w.accepted(), 1);
    w.retry_append(1, 1, 1, next, buf).unwrap();
    w.append(1, 1, &[Signed(-128)], buf).unwrap();
    let size = w.finish().unwrap();
    assert_eq!((size.frames, size.bytes), (3, 64));
    let file = w.into_inner().bytes;
    assert_eq!(&file[22..26], &3_u32.to_be_bytes());
    assert_eq!(&file[54..], &[255, 255, 254, 18, 52, 86, 255, 255, 128, 0]);
}

#[test]
fn inspection_exhaustion_keeps_the_odd_prefix_and_pad() {
    let mut w = opened(9, false);
    let buf = &mut [0; 6];
    w.append(1, 1, &[Signed(513)], buf).unwrap();
    let cause = failure(w.append(1, 2, &[Signed(i32::MAX), Signed(0)], buf));
    assert_ne!(failure(w.retry_append(1, 1, 1, &[Signed(0)], buf)), cause);
    assert_eq!(failure(w.finish()), cause);
    let size = w.finish_prefix().unwrap().size;
    assert_eq!((size.frames, size.bytes), (1, 58));
    let file = w.into_inner().bytes;
    assert_eq!(&file[4..8], &50_u32.to_be_bytes());
    assert_eq!(&file[22..26], &1_u32.to_be_bytes());
    assert_eq!(&file[42..46], &11_u32.to_be_bytes());
    assert_eq!(&file[54..], &[0, 2, 1, 0]);
}

#[test]
fn empty_salvage_and_terminal_short_pad() {
    for frames in [0, 1] {
        let mut w = opened(96, true);
        if frames == 1 {
            w.append(1, 1, &[Signed(1)], &mut [0; 3]).unwrap();
        }
        let _ = w.append(1, 1, &[Signed(i32::MAX)], &mut [0; 3]);
        let cause = failure(w.finish());
        if frames == 0 {
            let size = w.finish_prefix().unwrap().size;
            assert_eq!((size.frames, size.bytes), (0, 54));
            assert_eq!(w.into_inner().bytes.len(), 54);
        } else {
            assert!(w.finish_prefix().is_err());
            assert_ne!(failure(w.finish()), cause);
            assert!(w.finish_prefix().is_err());
            assert!(w.retry_append(1, 1, 1, &[Signed(0)], &mut [0; 3]).is_err());
        }
    }
}
