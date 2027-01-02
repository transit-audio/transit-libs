#![forbid(unsafe_code)]

use transit_audio_file_aiff::{Inspector, Layout, Limits, Padding, Reader, Sample, SizeMode};
use transit_audio_file_aiff::{Revision, Window};

const BUDGET: u64 = 1 << 34;
fn limits() -> Limits {
    Limits {
        extent: BUDGET,
        inspected: BUDGET,
        skipped: BUDGET,
        chunks: 64,
        metadata_bytes: BUDGET,
        descriptors: 64,
        requests: BUDGET,
        channels: 32767,
        frames: BUDGET,
        block_bytes: BUDGET,
        scratch: BUDGET,
        work: BUDGET,
    }
}

fn chunk(file: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    file.extend(id);
    file.extend((data.len() as u32).to_be_bytes());
    file.extend(data);
    if data.len() % 2 == 1 {
        file.push(0);
    }
}

fn synth(tag: Option<&[u8; 4]>, bits: u16, channels: u16, frames: u32) -> Vec<u8> {
    let mut file = b"FORM\0\0\0\0".to_vec();
    if tag.is_some() {
        file.extend(b"AIFC");
        chunk(&mut file, b"FVER", &0xa2805140_u32.to_be_bytes());
    } else {
        file.extend(b"AIFF");
    }
    let mut common = channels.to_be_bytes().to_vec();
    common.extend(frames.to_be_bytes());
    common.extend(bits.to_be_bytes());
    common.extend([0x40, 0x0e, 0xbb, 0x80, 0, 0, 0, 0, 0, 0]);
    if let Some(code) = tag {
        common.extend(code);
        common.extend([0, 0]);
    }
    chunk(&mut file, b"COMM", &common);
    let mut sound = vec![0; 8];
    for i in 0..frames * u32::from(channels) {
        let word = i.wrapping_mul(0x9e37_79b9) ^ 0x8100_0000;
        match tag {
            Some(b"fl32" | b"FL32") => sound.extend(word.to_be_bytes()),
            Some(b"fl64" | b"FL64") => {
                sound.extend(word.to_be_bytes());
                sound.extend((!word).to_be_bytes());
            }
            _ => {
                let aligned = word & (u32::MAX << (32 - bits));
                let mut bytes = aligned.to_be_bytes();
                let code = &mut bytes[..usize::from(bits.div_ceil(8))];
                if tag == Some(b"sowt") {
                    code.reverse();
                }
                sound.extend_from_slice(code);
            }
        }
    }
    chunk(&mut file, b"SSND", &sound);
    let size = (file.len() - 8) as u32;
    file[4..8].copy_from_slice(&size.to_be_bytes());
    file
}

fn generated_sample(tag: Option<&[u8; 4]>, bits: u16, index: usize) -> Sample {
    // Derive the code from the generator's sequence and the input parameters,
    // independently of the reader's encoding classification and byte assembly.
    let word = (index as u32).wrapping_mul(0x9e37_79b9) ^ 0x8100_0000;
    match tag {
        Some(b"fl32" | b"FL32") => Sample::Float32(word),
        Some(b"fl64" | b"FL64") => Sample::Float64((u64::from(word) << 32) | u64::from(!word)),
        _ => Sample::Signed((word as i32) >> (32 - bits)),
    }
}

fn editor(layout: &Layout, file: &[u8], tag: Option<&[u8; 4]>, bits: u16) {
    let n = layout.frames;
    let channels = usize::from(layout.channels);
    let stride = layout.stride as usize;
    let start = layout.sound.as_ref().unwrap().audio.start as usize;
    let mut scratch = vec![0; stride];
    let mut reference = vec![Sample::Signed(0); n as usize * channels];
    let mut linear = Reader::new(layout, Revision(1), Padding::Reject, limits(), &mut scratch).unwrap();
    let end = linear.read(Window { revision: Revision(1), at: start as u64, bytes: &file[start..] }, true, &mut reference).unwrap();
    assert_eq!(end.next_frame, n);
    assert_eq!(end.consumed, n as usize * stride);
    assert_eq!(end.produced_frames, n as usize);
    for (i, sample) in reference.iter().enumerate() {
        assert_eq!(*sample, generated_sample(tag, bits, i), "sample {i}");
    }
    let mut reader = Reader::new(layout, Revision(1), Padding::Reject, limits(), &mut scratch).unwrap();
    let cases =
        [("small", 0, 1), ("continue", 1, 2), ("cross256", 254, 5), ("forward", n - 19, 7), ("backward", 2, 3), ("resume", 5, 1), ("last", n - 1, 1)];
    for (pattern, index, count) in cases {
        let before = reader.usage();
        let cursor = reader.progress().next_frame;
        if cursor != index {
            assert_eq!(reader.seek(Revision(1), index).unwrap().next_frame, index);
        }
        let offset = start + index as usize * stride;
        let bytes = count * stride;
        let mut out = vec![Sample::Signed(0); count * channels];
        let p = reader.read(Window { revision: Revision(1), at: offset as u64, bytes: &file[offset..offset + bytes] }, false, &mut out).unwrap();
        assert_eq!(p.next_frame, index + count as u32);
        assert_eq!(p.produced_frames, count);
        assert_eq!(p.consumed, bytes);
        let first = index as usize * channels;
        assert_eq!(out, reference[first..first + out.len()]);
        let after = reader.usage();
        let requests = after.requests - before.requests;
        let inspected = after.inspected - before.inspected;
        let work = after.work - before.work;
        let skipped = after.skipped - before.skipped;
        assert_eq!(inspected, bytes as u64);
        assert_eq!(requests, 1);
        assert_eq!(work, inspected + 1 + u64::from(cursor != index));
        assert_eq!(skipped, u64::from(cursor.abs_diff(index)) * u64::from(layout.stride));
        println!(
            "{:?}/{}/{channels} {pattern} reader_requests={requests} bytes={inspected} skipped={skipped} work={work}",
            layout.code, layout.precision
        );
    }
    assert!(reader.progress().need.is_none());
    let before = reader.usage();
    assert!(reader.seek(Revision(1), n + 1).is_err());
    let after = reader.usage();
    assert_eq!(after.work - before.work, 1);
    assert_eq!(after.requests, before.requests);
    assert_eq!(after.inspected, before.inspected);
    assert_eq!(after.skipped, before.skipped);
    assert_eq!(reader.progress().next_frame, n);

    let sentinel = Sample::Signed(1234567);
    let mut out = vec![sentinel; channels];
    reader.seek(Revision(1), 0).unwrap();
    reader.read(Window { revision: Revision(1), at: start as u64, bytes: &file[start..start + stride] }, false, &mut out).unwrap();
    assert_eq!(out, reference[..channels]);
    if stride > 1 {
        let offset = start + stride;
        let partial = reader.read(Window { revision: Revision(1), at: offset as u64, bytes: &file[offset..offset + 1] }, false, &mut out).unwrap();
        assert_eq!(partial.next_frame, 1);
        assert_eq!(partial.consumed, 1);
        assert_eq!(out, reference[..channels]);
        assert!(reader.seek(Revision(1), n + 1).is_err());
        assert_eq!(reader.progress().need.unwrap().offset, (offset + 1) as u64);
        reader.read(Window { revision: Revision(1), at: (offset + 1) as u64, bytes: &file[offset + 1..offset + stride] }, false, &mut out).unwrap();
        assert_eq!(out, reference[channels..2 * channels]);
        let offset = offset + stride;
        reader.read(Window { revision: Revision(1), at: offset as u64, bytes: &file[offset..offset + 1] }, false, &mut out).unwrap();
        reader.seek(Revision(1), 0).unwrap();
        reader.read(Window { revision: Revision(1), at: start as u64, bytes: &file[start..start + stride] }, false, &mut out).unwrap();
        assert_eq!(out, reference[..channels]);
    }
    // Split the last four frames across two windows. A one-byte frame
    // cannot be split, so that case ends the first window on a boundary.
    reader.seek(Revision(1), n - 4).unwrap();
    let offset = start + (n as usize - 4) * stride;
    let split = offset + 2 * stride + stride / 2;
    let mut window = vec![sentinel; 4 * channels];
    let first = reader.read(Window { revision: Revision(1), at: offset as u64, bytes: &file[offset..split] }, false, &mut window).unwrap();
    assert_eq!(first.consumed, split - offset);
    assert_eq!(first.produced_frames, 2);
    assert_eq!(first.next_frame, n - 2);
    assert_eq!(first.need.unwrap().offset, split as u64);
    let tail = &reference[reference.len() - 4 * channels..];
    assert_eq!(window[..2 * channels], tail[..2 * channels]);
    assert!(window[2 * channels..].iter().all(|&x| x == sentinel));

    let remaining = start + n as usize * stride - split;
    let mut overshoot = file[split..].to_vec();
    overshoot.resize(remaining + 2 * stride, 0xa5);
    let mut resumed = vec![sentinel; 6 * channels];
    resumed[..first.produced_frames * channels].copy_from_slice(&window[..first.produced_frames * channels]);
    let last = reader
        .read(Window { revision: Revision(1), at: split as u64, bytes: &overshoot }, true, &mut resumed[first.produced_frames * channels..])
        .unwrap();
    assert_eq!(last.consumed, remaining);
    assert_eq!(last.produced_frames, 2);
    assert_eq!(last.next_frame, n);
    assert!(last.need.is_none());
    assert_eq!(&resumed[..4 * channels], tail);
    assert!(resumed[4 * channels..].iter().all(|&x| x == sentinel));

    // An unexpected physical end commits the two whole frames even on error.
    reader.seek(Revision(1), n - 4).unwrap();
    window.fill(sentinel);
    assert!(matches!(
        reader.read(Window { revision: Revision(1), at: offset as u64, bytes: &file[offset..split] }, true, &mut window),
        Err(transit_audio_file_aiff::ReadError::Input(transit_audio_file_aiff::Error::Truncated(_)))
    ));
    assert_eq!(reader.progress().next_frame, n - 2);
    assert_eq!(&window[..2 * channels], &tail[..2 * channels]);
    assert!(window[2 * channels..].iter().all(|&x| x == sentinel));
}

fn check(tag: Option<&[u8; 4]>, bits: u16, channels: u16) {
    let frames = if channels > 8 { 281 } else { 4099 };
    let file = synth(tag, bits, channels, frames);
    let mut inspector = Inspector::new(Revision(1), SizeMode::Strict, limits(), Some(file.len() as u64), None);
    let mut at = 0;
    for _ in 0..64 {
        match inspector.feed(Window { revision: Revision(1), at, bytes: &file[at as usize..] }, true) {
            Ok(step) => {
                if let Some(layout) = inspector.layout() {
                    assert_eq!(layout.frames, frames);
                    assert_eq!(layout.channels, channels);
                    assert_eq!(u16::from(layout.precision), bits);
                    editor(layout, &file, tag, bits);
                    return;
                }
                at = step.need.unwrap().offset;
            }
            Err(err) => panic!("{tag:?}/{bits}/{channels}: {err:?}"),
        }
    }
    panic!("inspection failed to finish");
}

#[test]
fn synthetic_editor() {
    for channels in 1..=8 {
        for bits in 1..=32 {
            check(None, bits, channels);
            check(Some(b"NONE"), bits, channels);
            check(Some(b"sowt"), bits, channels);
            check(Some(b"twos"), bits, channels);
        }
        for (tag, bits) in [(b"in24", 24), (b"in32", 32), (b"fl32", 32), (b"fl64", 64), (b"FL32", 32), (b"FL64", 64)] {
            check(Some(tag), bits, channels);
        }
    }
    check(None, 8, 32767);
}

#[test]
#[ignore = "exhaustive channel sweep, run in release mode"]
fn every_channel_count() {
    const FRAMES: u32 = 4096;
    // Virtual sound data consists of a repeating byte ramp. A two-frame
    // window and 255 extra bytes cover every phase of the ramp.
    let ramp: Vec<_> = (0..=255u8).cycle().take(2 * 32767 + 255).collect();
    let expected: Vec<_> = ramp.iter().map(|&x| Sample::Signed(i32::from(x as i8))).collect();
    let mut scratch = vec![0; 32767];
    let mut out = vec![Sample::Signed(0); 2 * 32767];
    for channels in 1..=32767u16 {
        let width = usize::from(channels);
        let payload = FRAMES * u32::from(channels);
        let mut header = synth(None, 8, channels, 0);
        assert_eq!(header.len(), 54);
        header[4..8].copy_from_slice(&(46 + payload).to_be_bytes());
        header[22..26].copy_from_slice(&FRAMES.to_be_bytes());
        header[42..46].copy_from_slice(&(8 + payload).to_be_bytes());
        let length = 54 + u64::from(payload);
        let mut inspector = Inspector::new(Revision(1), SizeMode::Strict, limits(), Some(length), None);
        let mut at = 0;
        for _ in 0..16 {
            let input = if at == length { &[][..] } else { &header[at as usize..] };
            let step = inspector.feed(Window { revision: Revision(1), at, bytes: input }, at == length).unwrap();
            if inspector.layout().is_some() {
                break;
            }
            at = step.need.unwrap().offset;
        }
        let layout = inspector.layout().unwrap();
        assert_eq!(layout.channels, channels);
        assert_eq!(layout.frames, FRAMES);
        let mut reader = Reader::new(layout, Revision(1), Padding::Reject, limits(), &mut scratch[..width]).unwrap();
        for (index, count) in [(0, 1), (1, 1), (255, 2), (4001, 1), (3, 1), (4, 1), (4095, 1)] {
            let before = reader.usage();
            let cursor = reader.progress().next_frame;
            if cursor != index {
                assert_eq!(reader.seek(Revision(1), index).unwrap().next_frame, index);
            }
            let position = index as usize * width;
            let phase = position % 256;
            let bytes = count * width;
            let p = reader
                .read(Window { revision: Revision(1), at: 54 + position as u64, bytes: &ramp[phase..phase + bytes] }, false, &mut out[..bytes])
                .unwrap();
            assert_eq!(p.next_frame, index + count as u32);
            assert_eq!(p.consumed, bytes);
            assert_eq!(out[..bytes], expected[phase..phase + bytes]);
            let after = reader.usage();
            assert_eq!(after.requests - before.requests, 1);
            assert_eq!(after.inspected - before.inspected, bytes as u64);
            assert_eq!(after.work - before.work, bytes as u64 + 1 + u64::from(cursor != index));
            assert_eq!(after.skipped - before.skipped, u64::from(cursor.abs_diff(index)) * u64::from(channels));
        }
        assert!(reader.seek(Revision(1), FRAMES + 1).is_err());
        assert_eq!(reader.progress().next_frame, FRAMES);
    }
}
