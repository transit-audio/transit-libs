use super::*;

const GUARD: Sample = Sample::Float32(0xdeadcafe);

struct Case {
    bits: u16,
    tag: Option<[u8; 4]>,
    data: Vec<u8>,
    words: [Sample; 10],
}

fn cases() -> [Case; 6] {
    let i16s = [-32768, 32767, -1, 0, 1, 0x1234, -0x1235, 128, -256, 0x4567].map(Sample::Signed);
    let i32s = [i32::MIN, i32::MAX, -1, 0, 1, 0x12345678, -0x12345679, 0x0180fe02, -0x0180fe03, 0x42a5c37e].map(Sample::Signed);
    [
        Case {
            bits: 8,
            tag: None,
            data: o::hex("80 7f ff 00 01 12 ed 40 c0 56"),
            words: [-128, 127, -1, 0, 1, 18, -19, 64, -64, 86].map(Sample::Signed),
        },
        Case { bits: 16, tag: None, data: o::hex("8000 7fff ffff 0000 0001 1234 edcb 0080 ff00 4567"), words: i16s },
        Case { bits: 16, tag: Some(*b"sowt"), data: o::hex("0080 ff7f ffff 0000 0100 3412 cbed 8000 00ff 6745"), words: i16s },
        Case {
            bits: 32,
            tag: None,
            data: o::hex(
                "80000000 7fffffff ffffffff 00000000 00000001
                             12345678 edcba987 0180fe02 fe7f01fd 42a5c37e",
            ),
            words: i32s,
        },
        Case {
            bits: 32,
            tag: Some(*b"sowt"),
            data: o::hex(
                "00000080 ffffff7f ffffffff 00000000 01000000
                             78563412 87a9cbed 02fe8001 fd017ffe 7ec3a542",
            ),
            words: i32s,
        },
        Case {
            bits: 64,
            tag: Some(*b"fl64"),
            data: o::hex(
                "0000000000000000 8000000000000000 0000000000000001 800fffffffffffff
                             4000000000000000 7fefffffffffffff 7ff0000000000000 fff0000000000000
                             7ff800000000cafe fff0000000000123",
            ),
            words: o::F64.map(Sample::Float64),
        },
    ]
}

fn run_case(case: &Case, channels: usize, layout: &Layout, cut: usize, capacity: usize, policy: Limits) {
    let base = layout.sound.as_ref().unwrap().audio.start;
    let data = &case.data;
    let stride = usize::from(case.bits / 8) * channels;
    let mut scratch = [0x5a; 16];
    let mut expected = [0x5a; 16];
    let mut at = 0;
    let mut work = 0;
    let mut requests = 0;
    {
        let mut reader = Reader::new(layout, Padding::Warn, policy, &mut scratch[..stride]).unwrap();
        while at < data.len() {
            let start = at;
            let frame = start / stride;
            let end = if start < cut { cut } else { data.len() };
            let stop = end.min((frame + capacity) * stride);
            let mut out = [GUARD; 12];
            let result = reader.read(base + start as u64, &data[start..end], end == data.len(), &mut out[..capacity * channels]);
            let mut denied = None;
            if work == policy.work {
                denied = Some(("work", policy.work, work, work + 1));
            } else {
                requests += 1;
                work += 1;
                while at < stop {
                    let staged = at % stride;
                    let take = (stop - at).min(stride - staged);
                    let next = at + take;
                    if work + take as u64 > policy.work {
                        denied = Some(("work", policy.work, work, work + take as u64));
                        break;
                    }
                    work += take as u64;
                    if next as u64 > policy.inspected {
                        denied = Some(("inspected", policy.inspected, at as u64, next as u64));
                        break;
                    }
                    expected[staged..staged + take].copy_from_slice(&data[at..next]);
                    at = next;
                }
            }
            let progress = reader.progress();
            let count = at / stride - frame;
            assert_eq!((progress.consumed, progress.produced), (at - start, count));
            assert_eq!(progress.next_frame as usize, at / stride);
            assert!(progress.warning.is_none());
            if at == data.len() {
                assert!(progress.need.is_none());
            } else {
                let need = progress.need.unwrap();
                assert_eq!(need.offset, base + at as u64);
                assert_eq!(need.bytes, (stride - at % stride) as u64);
            }
            assert_eq!(&out[..count * channels], &case.words[frame * channels..(frame + count) * channels]);
            assert!(out[count * channels..].iter().all(|&w| w == GUARD));
            let u = reader.usage();
            assert_eq!((u.work, u.requests, u.inspected, u.skipped), (work, requests, at as u64, 0));
            if let Some(diag) = denied {
                match result {
                    Err(ReadError::Input(Error::Limit { resource, limit, used, required })) => {
                        assert_eq!((resource, limit, used, required), diag);
                    }
                    _ => panic!("missing denial for {diag:?}"),
                }
                break;
            }
            let p = result.unwrap();
            assert_eq!((p.consumed, p.produced), (at - start, count));
            assert!(at > start);
        }
    }
    assert_eq!(scratch, expected, "bits={} tag={:?} channels={channels} cut={cut} at={at}", case.bits, case.tag);
}

#[test]
fn contiguous_split_and_denied_fullwidth_reads() {
    for case in cases() {
        for channels in [1, 2] {
            let frames = case.words.len() / channels;
            let file = o::file(channels as u16, frames as u32, case.bits, case.tag, &case.data);
            let inspector = inspect(&file).unwrap();
            let layout = inspector.layout().unwrap();
            let stride = case.data.len() / frames;
            assert_eq!(layout.stride as usize, stride);
            assert_eq!(layout.frames as usize, frames);
            assert_eq!(layout.code, case.tag);
            assert_eq!(u16::from(layout.precision), case.bits);
            if case.tag == Some(*b"sowt") {
                assert_eq!(layout.encoding, Encoding::SignedLittle);
            }
            for cut in 0..=case.data.len() {
                for capacity in [1, 2, frames] {
                    run_case(&case, channels, layout, cut, capacity, limits());
                }
            }
            for cut in [0, 1, stride, 2 * stride + 1, case.data.len() - 1] {
                for budget in 0..=case.data.len() as u64 + 2 {
                    let mut policy = limits();
                    policy.work = budget;
                    run_case(&case, channels, layout, cut, frames, policy);
                    let mut policy = limits();
                    policy.inspected = budget;
                    run_case(&case, channels, layout, cut, frames, policy);
                }
            }
        }
    }
}
