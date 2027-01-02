use super::*;

#[derive(Clone, Copy)]
struct Patch {
    offset: u64,
    data: [u8; 36],
    len: usize,
}

struct VirtualSink {
    header: usize,
    patches: [Patch; 4],
    count: usize,
    calls: usize,
    fail_at: usize,
    short: bool,
}

impl VirtualSink {
    fn push(&mut self, offset: u64, bytes: &[u8]) {
        let patch = &mut self.patches[self.count];
        patch.offset = offset;
        patch.data[..bytes.len()].copy_from_slice(bytes);
        patch.len = bytes.len();
        self.count += 1;
    }
}

impl Sink for VirtualSink {
    type Failure = ();

    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, ()> {
        self.calls += 1;
        if self.calls == 1 {
            assert_eq!((offset, bytes.len()), (0, self.header));
            assert_eq!(&bytes[..4], b"RIFF");
            assert_eq!(&bytes[4..8], &(self.header as u32 - 8).to_le_bytes());
            assert_eq!(&bytes[8..16], b"WAVEJUNK");
            assert_eq!(&bytes[16..20], &28_u32.to_le_bytes());
            assert_eq!(&bytes[20..48], &[0; 28]);
            assert_eq!(&bytes[self.header - 8..], b"data\0\0\0\0");
            if self.header == 116 {
                assert_eq!(&bytes[96..108], b"fact\x04\0\0\0\0\0\0\0");
            }
        } else {
            let index = self.calls - 2;
            assert!(index < self.count);
            let expected = &self.patches[index];
            assert_eq!(offset, expected.offset);
            assert_eq!(bytes, &expected.data[..expected.len]);
            if index == self.fail_at {
                return if self.short { Ok(bytes.len() - 1) } else { Err(()) };
            }
        }
        Ok(bytes.len())
    }
}

fn exercise(encoding: Encoding, channels: u16, frames: u64, payload: u64, rf64: bool) {
    let header = match encoding {
        Encoding::Pcm16 => 80,
        Encoding::Float32 => 116,
        _ => 104,
    };
    let end = header + payload;
    let bytes = end + (payload & 1);
    let size = Size { frames, bytes, rf64 };
    let format = Format { rate: 48000, channels, mask: None, encoding };
    let limits = Limits { frames, block_frames: frames, extent: bytes, samples: u64::MAX, requests: u64::MAX, bytes: u64::MAX, work: u64::MAX };
    let mut plan = VirtualSink {
        header: header as usize,
        patches: [Patch { offset: 0, data: [0; 36], len: 0 }; 4],
        count: 0,
        calls: 0,
        fail_at: 0,
        short: false,
    };
    if end != bytes {
        plan.push(end, &[0]);
    }
    let mut outer = *b"RIFF\xff\xff\xff\xff";
    if rf64 {
        let mut ds = [0; 36];
        ds[..4].copy_from_slice(b"ds64");
        ds[4..8].copy_from_slice(&28_u32.to_le_bytes());
        ds[8..16].copy_from_slice(&(bytes - 8).to_le_bytes());
        ds[16..24].copy_from_slice(&payload.to_le_bytes());
        ds[24..32].copy_from_slice(&frames.to_le_bytes());
        plan.push(12, &ds);
        plan.push(header - 4, &[255; 4]);
        outer[..4].copy_from_slice(b"RF64");
    } else {
        plan.push(header - 4, &u32::try_from(payload).unwrap().to_le_bytes());
        outer[4..].copy_from_slice(&u32::try_from(bytes - 8).unwrap().to_le_bytes());
    }
    if encoding == Encoding::Float32 {
        let fact = u32::try_from(frames).unwrap_or(u32::MAX);
        plan.push(104, &fact.to_le_bytes());
    }
    plan.push(0, &outer);

    for prefix in [false, true] {
        for fail_at in 0..=plan.count {
            for short in [false, true] {
                let sink = VirtualSink { fail_at, short, ..plan };
                let declared = if prefix { None } else { Some(frames) };
                let mut writer = Writer::new(sink, format, declared, limits);
                writer.begin().unwrap();
                prime(&mut writer, frames);
                let mut cost = writer.cost();
                let attempted = (fail_at + 1).min(plan.count);
                for patch in &plan.patches[..attempted] {
                    cost.requests += 1;
                    cost.bytes += patch.len as u64;
                    cost.work += patch.len as u64 + 1;
                }
                let expected = if fail_at == plan.count {
                    Ok(size)
                } else {
                    let patch = plan.patches[fail_at];
                    let offset = patch.offset;
                    if short { Err(Error::Short { offset, actual: patch.len - 1 }) } else { Err(Error::Io { offset, cause: () }) }
                };
                let result = if prefix { writer.finish_prefix().map(|report| report.size) } else { writer.finish() };
                assert_eq!(result, expected);
                assert_eq!(writer.accepted(), frames);
                assert_eq!(writer.finish(), Err(Error::State));
                assert_eq!(writer.finish_prefix(), Err(Error::State));
                assert_eq!(writer.begin(), Err(Error::State));
                assert_eq!(writer.fit(0), Err(Error::State));
                assert_eq!(writer.append(Planes::I16(&[]), &mut []), Err(Error::State));
                assert_eq!(writer.retry_append(frames, Planes::I16(&[]), &mut []), Err(Error::State));
                assert_eq!(writer.cost(), cost);
                assert_eq!(writer.into_inner().calls, attempted + 1);
            }
        }
    }
}

#[test]
fn pcm24_pad_and_size_boundaries() {
    exercise(Encoding::Pcm24, 1, 1_431_655_732, 4_294_967_196, false);
    exercise(Encoding::Pcm24, 1, 1_431_655_733, 4_294_967_199, true);
    exercise(Encoding::Pcm24, 1, 1_431_655_765, 4_294_967_295, true);
    exercise(Encoding::Pcm24, 1, 1_431_655_766, 4_294_967_298, true);
}

#[test]
fn classic_outer_and_data_boundaries() {
    exercise(Encoding::Pcm16, 1, 2_147_483_611, 4_294_967_222, false);
    exercise(Encoding::Pcm16, 1, 2_147_483_612, 4_294_967_224, true);
    exercise(Encoding::Pcm16, 1, 2_147_483_648, 4_294_967_296, true);
}

#[test]
fn float_outer_and_fact_boundaries() {
    exercise(Encoding::Float32, 2, 536_870_898, 4_294_967_184, false);
    exercise(Encoding::Float32, 2, 536_870_899, 4_294_967_192, true);
    exercise(Encoding::Float32, 1, 4_294_967_294, 17_179_869_176, true);
    exercise(Encoding::Float32, 1, 4_294_967_295, 17_179_869_180, true);
    exercise(Encoding::Float32, 1, 4_294_967_296, 17_179_869_184, true);
}
