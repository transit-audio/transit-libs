use super::*;

const RAW: Sample = Sample::Float64(0xfeed);
const MARK: u32 = 0x7fc01234;
const PLANES: usize = 3;
const ROOM: usize = 5;

// Each code and its power-of-two denominator fit exactly in binary64.
// The narrowing conversion is the only rounding step.
fn bits(x: i32, width: u16) -> u32 {
    ((f64::from(x) / (1_u64 << (width - 1)) as f64) as f32).to_bits()
}

fn observations(a: &Reader<'_>, b: &Reader<'_>) {
    assert_eq!(a.progress(), b.progress());
    assert_eq!(a.usage(), b.usage());
}

struct Trial<'a> {
    raw: Reader<'a>,
    other: Reader<'a>,
    width: u16,
    words: &'a [i32],
}

impl Trial<'_> {
    fn step(&mut self, at: u64, data: &[u8], eof: bool, capacity: usize, planar: bool) -> Result<Progress, ReadError> {
        let first = self.raw.progress().next_frame as usize;
        let mut raw = [RAW; ROOM * PLANES];
        let mut dst = [[f32::from_bits(MARK); ROOM]; PLANES];
        let slots = capacity * PLANES;
        let expected = self.raw.read(at, data, eof, &mut raw[..slots]);
        if planar {
            let mut planes = dst.each_mut().map(|p| &mut p[..capacity]);
            let actual = self.other.read_signed_planar(at, data, eof, &mut planes).expect("valid signed planar request");
            assert_eq!(actual, expected);
        } else {
            let mut interleaved = [RAW; ROOM * PLANES];
            let actual = self.other.read(at, data, eof, &mut interleaved[..slots]);
            assert_eq!(actual, expected);
            assert_eq!(interleaved, raw);
        }
        observations(&self.raw, &self.other);
        let produced = self.raw.progress().produced;
        assert!(produced <= capacity);
        for (channel, plane) in dst.iter().enumerate() {
            for (j, value) in plane.iter().enumerate() {
                let i = j * PLANES + channel;
                if j < produced {
                    let x = self.words[first * PLANES + i];
                    assert_eq!(raw[i], Sample::Signed(x));
                    if planar {
                        assert_eq!(value.to_bits(), bits(x, self.width), "width={} frame={} channel={channel} code={x}", self.width, first + j);
                        continue;
                    }
                } else {
                    assert_eq!(raw[i], RAW);
                }
                assert_eq!(value.to_bits(), MARK);
            }
        }
        expected
    }

    fn seek(&mut self, frame: u32) {
        assert_eq!(self.raw.seek(frame), self.other.seek(frame));
        observations(&self.raw, &self.other);
    }

    fn invalid_shapes(&mut self) {
        let mut dst = [[f32::from_bits(MARK); 2]; 4];
        for count in [0, 1, 2, 4] {
            let mut planes = dst.each_mut().map(|p| &mut p[..]);
            assert!(self.other.read_signed_planar(u64::MAX, &[1], true, &mut planes[..count]).is_none());
            observations(&self.raw, &self.other);
        }
        let [a, b, c, _] = &mut dst;
        assert!(self.other.read_signed_planar(0, &[], true, &mut [a, &mut b[..1], c]).is_none());
        observations(&self.raw, &self.other);
        assert!(dst.iter().flatten().all(|x| x.to_bits() == MARK));
    }
}

fn compare(l: &Layout, words: &[i32], padding: Padding, policy: Limits, run: impl FnOnce(&mut Trial<'_>)) {
    let mut a = [0x5a; 12];
    let mut b = a;
    let stride = l.stride as usize;
    assert_eq!(usize::from(l.channels), PLANES);
    {
        let mut t = Trial {
            raw: Reader::new(l, padding, policy, &mut a[..stride]).unwrap(),
            other: Reader::new(l, padding, policy, &mut b[..stride]).unwrap(),
            width: u16::from(l.precision),
            words,
        };
        run(&mut t);
        observations(&t.raw, &t.other);
    }
    assert_eq!(a, b);
}

#[test]
fn every_depth_order_split_and_padding_mode() {
    assert_eq!(bits(0, 1), 0);
    for case in o::integers() {
        let p = inspect(&case.file).unwrap();
        let l = p.layout().unwrap();
        let base = case.audio.start as u64;
        let data = &case.file[case.audio.clone()];
        for mode in [Padding::Warn, Padding::Reject] {
            for cut in 0..=data.len() {
                compare(l, &case.samples, mode, limits(), |t| {
                    let first = t.step(base, &data[..cut], false, ROOM, true);
                    let result = if first.is_ok() { t.step(base + cut as u64, &data[cut..], true, ROOM, true) } else { first };
                    if case.first_warning.is_some() && matches!(mode, Padding::Reject) {
                        assert!(matches!(result, Err(ReadError::Noncanonical(Location { frame: 1, channel: 1 }))));
                        assert_eq!(t.other.progress().next_frame, 1);
                        let _ = t.step(base + data.len() as u64, &[], true, 1, true);
                        let _ = t.step(base + data.len() as u64, &[], true, 1, false);
                        t.seek(0);
                        assert_eq!(t.step(base, data, false, 1, true).unwrap().produced, 1);
                    } else {
                        assert_eq!(result.unwrap().next_frame, 2);
                    }
                });
            }
        }
    }
}

fn rounding_file(tag: Option<o::Tag>, width: u16) -> (Vec<u8>, [i32; 12]) {
    let hi = ((1_i64 << (width - 1)) - 1) as i32;
    let words = [0, 1, 0, -1, !hi, hi, 16_777_217, -16_777_219, 0, -16_777_217, 16_777_219, hi - 1];
    let mut payload = Vec::new();
    for x in words {
        let stored = (x as u32) << (32 - width);
        if tag == Some(*b"sowt") { payload.extend(stored.to_le_bytes()) } else { payload.extend(stored.to_be_bytes()) }
    }
    let mut file = o::file(3, 4, width, tag, &payload);
    file.extend([0xa5; 24]);
    (file, words)
}

#[test]
fn ties_and_positive_zero_on_end_planes() {
    assert_eq!(bits(i32::MAX, 32), 1.0_f32.to_bits());
    assert_eq!(bits(16_777_217, 32), 0x3c000000);
    assert_eq!(bits(16_777_219, 32), 0x3c000002);
    for width in 26..=32 {
        for tag in o::PCM.into_iter().chain((width == 32).then_some(Some(*b"in32"))) {
            let (file, words) = rounding_file(tag, width);
            let p = inspect(&file).unwrap();
            let l = p.layout().unwrap();
            let base = l.sound.as_ref().unwrap().audio.start;
            let data = &file[base as usize..];
            compare(l, &words, Padding::Reject, limits(), |t| {
                let all = t.step(base, data, true, ROOM, true).unwrap();
                assert_eq!((all.consumed, all.produced), (48, 4));
                assert_eq!(t.step(base + 48, &data[48..], true, ROOM, true).unwrap().consumed, 0);
                t.seek(2);
                t.step(base + 24, &data[24..], true, 2, true).unwrap();
            });
        }
    }
}

#[test]
fn alternate_destinations_and_preserve_staged_bytes() {
    for tag in [None, Some(*b"sowt"), Some(*b"in32")] {
        let (file, words) = rounding_file(tag, 32);
        let p = inspect(&file).unwrap();
        let l = p.layout().unwrap();
        let base = l.sound.as_ref().unwrap().audio.start;
        let data = &file[base as usize..];
        for start_planar in [true, false] {
            for cut in 13..24 {
                compare(l, &words, Padding::Warn, limits(), |t| {
                    let first = t.step(base, &data[..cut], false, ROOM, start_planar).unwrap();
                    assert_eq!((first.consumed, first.produced), (cut, 1));
                    t.invalid_shapes();
                    let at = base + cut as u64;
                    let _ = t.step(at, &data[cut..], false, 0, true);
                    let _ = t.step(at, &[], false, 1, true);
                    assert!(matches!(t.step(at + 1, &data[cut..], false, 1, true), Err(ReadError::Input(Error::WrongOffset { .. }))));
                    let second = t.step(at, &data[cut..31], false, 2, !start_planar).unwrap();
                    assert_eq!((second.consumed, second.produced), (31 - cut, 1));
                    t.invalid_shapes();
                    let last = t.step(base + 31, &data[31..], true, ROOM, start_planar).unwrap();
                    assert_eq!((last.consumed, last.produced), (17, 2));
                    t.seek(0);
                    t.step(base, &data[..cut], false, ROOM, true).unwrap();
                    t.seek(5);
                    t.seek(1);
                    t.step(base + 12, &data[12..], true, ROOM, false).unwrap();
                });
            }
        }
    }
}

#[test]
fn eof_at_every_byte_and_budget_retry() {
    for tag in [Some(*b"in24"), Some(*b"sowt")] {
        let words = [-8388608, 0, 8388607, 0, -1, 1, 0x123456, -0x123457, 0];
        let bytes = if tag == Some(*b"in24") {
            o::hex("800000 000000 7fffff 000000 ffffff 000001 123456 edcba9 000000")
        } else {
            o::hex("000080 000000 ffff7f 000000 ffffff 010000 563412 a9cbed 000000")
        };
        let file = o::file(3, 3, 24, tag, &bytes);
        let p = inspect(&file).unwrap();
        let l = p.layout().unwrap();
        let base = l.sound.as_ref().unwrap().audio.start;
        for end in 0..bytes.len() {
            compare(l, &words, Padding::Warn, limits(), |t| {
                let result = t.step(base, &bytes[..end], true, ROOM, true);
                assert!(matches!(result, Err(ReadError::Input(Error::Truncated(_)))));
                assert_eq!(t.other.progress().next_frame as usize, end / 9);
                let _ = t.step(base + end as u64, &bytes[end..], true, ROOM, true);
            });
        }
        for limit in 0..=30 {
            for kind in 0..4 {
                let mut policy = limits();
                match kind {
                    0 => policy.work = limit,
                    1 => policy.inspected = limit,
                    2 => policy.block_bytes = limit,
                    _ => policy.requests = limit,
                }
                for cut in [0, 1, 9, 13] {
                    compare(l, &words, Padding::Warn, policy, |t| {
                        if cut != 0 {
                            let _ = t.step(base, &bytes[..cut], false, ROOM, true);
                        }
                        for planar in [true, true, false] {
                            let at = t.raw.progress().need.map_or(base + 27, |n| n.offset);
                            let index = (at - base) as usize;
                            let _ = t.step(at, &bytes[index..], true, ROOM, planar);
                        }
                    });
                }
            }
        }
    }
}

#[test]
fn final_channel_padding_precedes_commit() {
    let file = o::file(3, 2, 12, Some(*b"sowt"), &o::hex("0000 0080 f07f 1000 0000 f7ff"));
    let words = [0, -2048, 2047, 1, 0, -1];
    let p = inspect(&file).unwrap();
    let l = p.layout().unwrap();
    for padding in [Padding::Reject, Padding::Warn] {
        compare(l, &words, padding, limits(), |t| {
            let first = t.step(72, &file[72..83], false, ROOM, false).unwrap();
            assert_eq!(first.produced, 1);
            let result = t.step(83, &file[83..], true, ROOM, true);
            match padding {
                Padding::Reject => {
                    assert!(matches!(result, Err(ReadError::Noncanonical(Location { frame: 1, channel: 2 }))));
                    t.invalid_shapes();
                    let _ = t.step(84, &[], true, 1, true);
                    let _ = t.step(84, &[], true, 1, false);
                }
                Padding::Warn => {
                    let success = result.unwrap();
                    assert_eq!(success.produced, 1);
                    assert!(matches!(success.warning, Some(Location { frame: 1, channel: 2 })));
                }
            }
        });
    }
}

#[test]
fn floats_decline_without_observable_effects() {
    for (_, file) in o::floats() {
        let p = inspect(&file).unwrap();
        let l = p.layout().unwrap();
        let base = l.sound.as_ref().unwrap().audio.start;
        let data = &file[base as usize..];
        let split = l.stride as usize + 1;
        let mut a = [0; 16];
        let mut b = [0; 16];
        let mut left = [f32::from_bits(MARK); 8];
        let mut right = left;
        {
            let mut raw = Reader::new(l, Padding::Warn, limits(), &mut a).unwrap();
            let mut trial = Reader::new(l, Padding::Warn, limits(), &mut b).unwrap();
            let mut x = [RAW; 16];
            let mut y = x;
            raw.read(base, &data[..split], false, &mut x).unwrap();
            trial.read(base, &data[..split], false, &mut y).unwrap();
            let next = base + split as u64;
            assert!(trial.read_signed_planar(next, &data[split..], true, &mut [&mut left, &mut right]).is_none());
            observations(&raw, &trial);
            assert!(left.iter().chain(&right).all(|x| x.to_bits() == MARK));
            assert_eq!(raw.read(next, &data[split..], true, &mut x), trial.read(next, &data[split..], true, &mut y));
            assert_eq!(x, y);
            observations(&raw, &trial);
        }
        assert_eq!(a, b);
    }
}

// A usize overflow in capacity * channels would require more than
// usize::MAX simultaneously live, disjoint f32 elements. Safe callers
// cannot supply those planes. Never fabricate invalid slice metadata.
#[test]
fn staged_budget_edges_across_integer_widths() {
    for case in o::integers() {
        let p = inspect(&case.file).unwrap();
        let l = p.layout().unwrap();
        let base = case.audio.start as u64;
        let data = &case.file[case.audio.clone()];
        let total = data.len() as u64;
        for cut in case.stride + 1..data.len() {
            let at = base + cut as u64;
            for resource in ["work", "inspected", "requests"] {
                let exact = match resource {
                    "work" => total + 2,
                    "inspected" => total,
                    _ => 2,
                };
                for ceiling in [exact - 1, exact] {
                    let mut policy = limits();
                    match resource {
                        "work" => policy.work = ceiling,
                        "inspected" => policy.inspected = ceiling,
                        _ => policy.requests = ceiling,
                    }
                    compare(l, &case.samples, Padding::Warn, policy, |t| {
                        let head = t.step(base, &data[..cut], false, 2, cut % 2 == 1).unwrap();
                        assert_eq!((head.consumed, head.produced), (cut, 1));
                        t.invalid_shapes();
                        let result = t.step(at, &data[cut..], true, 1, true);
                        if ceiling == exact {
                            let tail = result.unwrap();
                            assert_eq!((tail.consumed, tail.produced), (data.len() - cut, 1));
                            assert_eq!(tail.next_frame, 2);
                            assert_eq!(tail.warning.is_some(), case.first_warning.is_some());
                        } else {
                            assert!(matches!(result,Err(ReadError::Input(Error::Limit{
                                    resource:which,limit,..
                                })) if which==resource && limit==ceiling));
                            let state = t.other.progress();
                            assert_eq!((state.consumed, state.produced, state.next_frame), (0, 0, 1));
                            assert_eq!(state.need.unwrap().offset, at);
                            t.invalid_shapes();
                            for planar in [true, false] {
                                assert!(matches!(t.step(at, &data[cut..], true, 1, planar), Err(ReadError::Input(Error::Limit { .. }))));
                                assert_eq!(t.other.progress().next_frame, 1);
                            }
                        }
                    });
                }
            }
        }
    }
}

#[test]
fn retry_smaller_fragment_after_denial() {
    for case in o::integers().filter(|c| c.first_warning.is_none()) {
        let p = inspect(&case.file).unwrap();
        let l = p.layout().unwrap();
        let base = case.audio.start as u64;
        let data = &case.file[case.audio.clone()];
        let mut policy = limits();
        policy.inspected = (case.stride - 1) as u64;
        compare(l, &case.samples, Padding::Reject, policy, |t| {
            t.step(base, &data[..1], false, 1, false).unwrap();
            assert!(matches!(t.step(base + 1, &data[1..], true, 2, true), Err(ReadError::Input(Error::Limit { resource: "inspected", .. }))));
            let retry = t.step(base + 1, &data[1..case.stride - 1], false, 1, true).unwrap();
            assert_eq!((retry.consumed, retry.produced), (case.stride - 2, 0));
            assert_eq!(retry.need.unwrap().bytes, 1);
            assert_eq!(t.other.usage().inspected, policy.inspected);
        });
    }
}

#[test]
#[ignore = "full-size final-channel unused-bit scan"]
fn late_padding_failure_keeps_whole_frame_uncommitted() {
    const FRAMES: usize = 65_536;
    const CHANNELS: usize = 16;
    const STRIDE: usize = CHANNELS * 4;
    let codes: [i32; CHANNELS] = std::array::from_fn(|i| match i {
        0 => -1_073_741_824,
        1 => 1_073_741_823,
        2 => 0,
        3 => 16_777_219,
        _ => -(i as i32),
    });
    for little in [false, true] {
        let mut frame = Vec::with_capacity(STRIDE);
        for code in codes {
            let word = (code as u32) << 1;
            frame.extend(if little { word.to_le_bytes() } else { word.to_be_bytes() });
        }
        let mut payload = frame.repeat(FRAMES);
        let last = payload.len() - if little { 4 } else { 1 };
        payload[last] |= 1;
        let tag = if little { Some(*b"sowt") } else { Some(*b"twos") };
        let file = o::file(CHANNELS as u16, FRAMES as u32, 31, tag, &payload);
        let inspector = inspect(&file).unwrap();
        let layout = inspector.layout().unwrap();
        let base = layout.sound.as_ref().unwrap().audio.start;
        let mut a = [0; STRIDE];
        let mut b = a;
        let mut raw = Reader::new(layout, Padding::Reject, limits(), &mut a).unwrap();
        let mut planar = Reader::new(layout, Padding::Reject, limits(), &mut b).unwrap();
        let mut out = vec![RAW; (FRAMES + 1) * CHANNELS];
        let mut planes = vec![f32::from_bits(MARK); (FRAMES + 1) * CHANNELS];
        let expected = raw.read(base, &payload, true, &mut out);
        let result = {
            let mut refs = planes.as_chunks_mut::<{ FRAMES + 1 }>().0.iter_mut().map(|plane| plane.as_mut_slice()).collect::<Vec<_>>();
            planar.read_signed_planar(base, &payload, true, &mut refs).unwrap()
        };
        assert_eq!(result, expected);
        assert!(matches!(result,Err(ReadError::Noncanonical(Location{frame,channel}))
                if frame as usize==FRAMES-1 && channel as usize==CHANNELS-1));
        observations(&raw, &planar);
        let progress = planar.progress();
        assert_eq!(progress.produced, FRAMES - 1);
        assert_eq!(progress.next_frame as usize, FRAMES - 1);
        for (channel, plane) in planes.as_chunks::<{ FRAMES + 1 }>().0.iter().enumerate() {
            let value = bits(codes[channel], 31);
            assert!(plane[..FRAMES - 1].iter().all(|x| x.to_bits() == value));
            assert!(plane[FRAMES - 1..].iter().all(|x| x.to_bits() == MARK));
        }
        for frame in out[..(FRAMES - 1) * CHANNELS].as_chunks::<CHANNELS>().0 {
            assert_eq!(*frame, codes.map(Sample::Signed));
        }
        assert!(out[(FRAMES - 1) * CHANNELS..].iter().all(|&x| x == RAW));
        assert_eq!(a, b);
    }
}
