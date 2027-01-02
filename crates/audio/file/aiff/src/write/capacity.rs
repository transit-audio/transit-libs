//! Exercise real appends at large offsets without materializing the prefix.
use super::*;
use core::cell::Cell;

struct Discard<'a>(&'a Cell<usize>);

impl Sink for Discard<'_> {
    type Failure = ();

    fn write_at(&mut self, _: u64, bytes: &[u8]) -> core::result::Result<usize, ()> {
        self.0.set(self.0.get() + 1);
        Ok(bytes.len())
    }
}

fn refusal(mode: SizeMode, boundary: FitError) {
    let maximum = match mode {
        SizeMode::Strict => 1_073_741_800,
        SizeMode::Unsigned => 2_147_483_624,
    };
    let limits = Limits {
        extent: u64::MAX,
        inspected: 128,
        skipped: 0,
        chunks: 2,
        metadata_bytes: 0,
        descriptors: 0,
        requests: 0,
        channels: 1,
        frames: u64::MAX,
        block_bytes: 128,
        scratch: 128,
        work: 512,
    };
    let calls = Cell::new(0);
    let mut writer = Writer::new(Discard(&calls), Format::Aiff16, 1, core::num::NonZeroU32::new(48_000).unwrap(), mode, limits);
    writer.begin().unwrap();
    let samples = [const { Sample::Signed(-1) }; 20];
    let mut scratch = [0; 40];
    let count = match boundary {
        FitError::FrameCount => {
            // Synthetic only. Both size modes exhaust FORM before this point.
            writer.frames = u32::MAX;
            1
        }
        FitError::FormLength | FitError::SoundLength => {
            writer.frames = maximum - 1;
            writer.append(1, 1, &samples[..1], &mut scratch).unwrap();
            assert_eq!(writer.accepted(), maximum);
            // SSND has 38 fewer overhead bytes, or 19 more mono i16 frames.
            if matches!(boundary, FitError::SoundLength) { 20 } else { 1 }
        }
        FitError::Policy(_) => unreachable!(),
    };
    let frames = writer.accepted();
    let writes = calls.get();
    let block = &samples[..count];
    let check = |error| match error {
        WriteError::Fit(reason) => assert_eq!(core::mem::discriminant(&reason), core::mem::discriminant(&boundary)),
        other => panic!("{other:?}"),
    };
    check(writer.append(1, count as u32, block, &mut scratch).unwrap_err());
    let usage = writer.usage();
    check(writer.finish().unwrap_err());
    check(writer.append(1, 1, &[], &mut scratch).unwrap_err());
    assert_eq!(writer.usage(), usage);
    check(writer.retry_append(frames, 1, count as u32, block, &mut scratch).unwrap_err());
    check(writer.finish().unwrap_err());
    assert_eq!(writer.accepted(), frames);
    assert_eq!(calls.get(), writes);
}

#[test]
fn actual_capacity_refusals_hold_until_recovery() {
    for mode in [SizeMode::Strict, SizeMode::Unsigned] {
        refusal(mode, FitError::FormLength);
        refusal(mode, FitError::SoundLength);
        refusal(mode, FitError::FrameCount);
    }
}
