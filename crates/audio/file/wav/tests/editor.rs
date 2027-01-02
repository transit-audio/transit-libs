use transit_audio_file_wav::{
    AccessError, Cursor, Descriptor, Dimension, Entry, Finding, Inspector, Limits, Need, Request, Revision, Selection, Span, Status, Window,
};

const REV: Revision = Revision(17);

// All audio is generated on demand, including the middle of the RF64 recording.
struct Recording {
    header: Vec<u8>,
    frames: u64,
    stride: u64,
    sample: u64,
    valid: u16,
}

impl Recording {
    fn new(tag: u16, bits: u16, channels: u16, frames: u64, rf64: bool) -> Self {
        Self::encode(tag, bits, channels, frames, rf64, None)
    }

    fn encode(tag: u16, bits: u16, channels: u16, frames: u64, rf64: bool, precision: Option<u16>) -> Self {
        let align = channels * (bits / 8);
        let stride = u64::from(align);
        let size = frames * stride;
        let mut h = Vec::new();
        h.extend_from_slice(if rf64 { b"RF64" } else { b"RIFF" });
        h.extend(u32::MAX.to_le_bytes());
        h.extend(b"WAVE");
        if rf64 {
            h.extend(b"ds64");
            h.extend(28u32.to_le_bytes());
            h.extend(0u64.to_le_bytes());
            h.extend(size.to_le_bytes());
            h.extend(frames.to_le_bytes());
            h.extend(0u32.to_le_bytes());
        }
        h.extend(b"fmt ");
        let length = if precision.is_some() {
            40u32
        } else if tag == 3 {
            18
        } else {
            16
        };
        h.extend(length.to_le_bytes());
        let format = if precision.is_some() { 0xfffe } else { tag };
        h.extend(format.to_le_bytes());
        h.extend(channels.to_le_bytes());
        h.extend(48000u32.to_le_bytes());
        h.extend((48000 * u32::from(align)).to_le_bytes());
        h.extend(align.to_le_bytes());
        h.extend(bits.to_le_bytes());
        if let Some(valid) = precision {
            h.extend(22u16.to_le_bytes());
            h.extend(valid.to_le_bytes());
            h.extend(0u32.to_le_bytes());
            h.extend(u32::from(tag).to_le_bytes());
            h.extend([0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]);
        } else if tag == 3 {
            h.extend(0u16.to_le_bytes());
        }
        if tag == 3 || precision.is_some() {
            h.extend(b"fact");
            h.extend(4u32.to_le_bytes());
            h.extend(u32::try_from(frames).unwrap().to_le_bytes());
        }
        h.extend(b"data");
        h.extend(if rf64 { u32::MAX } else { u32::try_from(size).unwrap() }.to_le_bytes());
        let form = h.len() as u64 - 8 + size + size % 2;
        if rf64 {
            h[20..28].copy_from_slice(&form.to_le_bytes());
        } else {
            h[4..8].copy_from_slice(&u32::try_from(form).unwrap().to_le_bytes());
        }
        Self { header: h, frames, stride, sample: u64::from(bits / 8), valid: precision.unwrap_or(bits) }
    }

    fn at(&self, frame: u64) -> u64 {
        self.header.len() as u64 + self.stride * frame
    }

    fn bytes(&self, start: u64, end: u64) -> Vec<u8> {
        assert!(start >= self.at(0) && end <= self.at(self.frames));
        (start..end)
            .map(|i| {
                let byte = (i.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 56) as u8;
                let index = (i - self.at(0)) % self.sample;
                let unused = (8 * (self.sample - index)).saturating_sub(u64::from(self.valid));
                if unused >= 8 { 0 } else { byte & (0xff << unused) }
            })
            .collect()
    }

    fn select(&self, first: u64, end: u64) -> Selection {
        let mut records = [Descriptor::EMPTY; 8];
        let mut entries = [Entry::EMPTY; 2];
        let mut findings = [Finding::EMPTY; 8];
        let eof = self.at(self.frames) + self.frames * self.stride % 2;
        let mut reader = Inspector::new(REV, 0, Some(eof), Limits::UNLIMITED, &mut records, &mut entries, &mut findings).unwrap();
        for _ in 0..128 {
            match reader.report().status {
                Status::Need(Need::Bytes(span)) => {
                    let bytes = &self.header[span.start as usize..span.end as usize];
                    reader.submit(Window { revision: REV, at: span.start, bytes }).unwrap();
                }
                Status::Need(Need::Presence(span)) => {
                    assert!(span.end <= eof);
                    reader.confirm(REV, span).unwrap();
                }
                Status::Need(Need::End(_)) => {
                    reader.declare_end(REV, eof).unwrap();
                }
                Status::Complete => break,
                Status::Stopped(stop) => panic!("{stop:?}"),
            }
        }
        assert!(reader.report().clean(), "{:?}", reader.findings());
        let data = reader.descriptors().iter().find(|d| d.id == *b"data").unwrap();
        let selection = reader.select(REV, data.occurrence, Span { start: self.at(first), end: self.at(end) }).unwrap();
        assert_eq!((selection.first(), selection.end()), (first, end));
        assert_eq!(u64::from(selection.layout().stride), self.stride);
        assert_eq!(selection.layout().valid_bits, self.valid);
        selection
    }
}

fn request(start: u64, count: u64) -> Request {
    Request { start, count, capacity: count, confirmed_end: None }
}

fn position(cursor: &Cursor<'_>) -> (u64, u64, u16) {
    let p = cursor.position();
    (p.frame, p.required, p.pending)
}

// A small contiguous sequential reference also works for distant sparse regions.
fn sequential(source: &Recording, start: u64, end: u64) -> Vec<u8> {
    let selection = source.select(start, end);
    let mut scratch = vec![0; source.stride as usize];
    let mut cursor = selection.cursor(REV, &mut scratch, Limits::UNLIMITED).unwrap();
    let mut result = Vec::new();
    while cursor.position().frame < end {
        let frame = cursor.position().frame;
        let next = (frame + 37).min(end);
        let bytes = source.bytes(source.at(frame), source.at(next));
        let delivery = cursor.read(Window { revision: REV, at: source.at(frame), bytes: &bytes }, request(frame, next - frame)).unwrap();
        assert!(delivery.staged.is_empty());
        assert_eq!(delivery.direct, bytes);
        assert_eq!(delivery.next.frame, next);
        result.extend_from_slice(delivery.direct);
    }
    result
}

fn exercise(source: Recording, far: u64, sparse: bool) {
    let selection = source.select(0, source.frames);
    let mut scratch = vec![0; source.stride as usize];
    let mut cursor = selection.cursor(REV, &mut scratch, Limits::UNLIMITED).unwrap();
    let near = sequential(&source, 0, if sparse { 80 } else { source.frames });
    let distant = sparse.then(|| sequential(&source, far - 4, source.frames));
    for (name, start, count, seek) in [
        ("small", 0, 3, false),
        ("continuation", 3, 5, false),
        ("cross-block", 63, 7, true),
        ("forward", far, 8, true),
        ("backward", 11, 2, true),
        ("resume", 13, 5, false),
        ("last", source.frames - 1, 1, true),
    ] {
        let before = cursor.usage();
        if seek {
            cursor.seek(REV, start).unwrap();
        }
        assert_eq!(position(&cursor), (start, source.at(start), 0));
        let finish = start + count;
        let mut output = Vec::new();
        let mut requests = 0;
        let mut offered = 0;
        let mut peak = before.get(Dimension::Offered);
        while cursor.position().frame < finish {
            let p = cursor.position();
            // End the first source block inside a frame whenever possible.
            let end = if name == "cross-block" && requests == 0 { source.at(64) + source.stride / 2 } else { source.at(finish) };
            let bytes = source.bytes(p.required, end);
            requests += 1;
            offered += bytes.len() as u64;
            peak = peak.max(bytes.len() as u64);
            let delivery = cursor.read(Window { revision: REV, at: p.required, bytes: &bytes }, request(p.frame, finish - p.frame)).unwrap();
            assert_eq!(delivery.consumed, bytes.len() as u64);
            assert_eq!(delivery.next.required, end);
            assert_eq!(delivery.staged.len() as u64, if p.pending > 0 { source.stride } else { 0 });
            output.extend_from_slice(delivery.staged);
            output.extend_from_slice(delivery.direct);
            assert!(requests <= 2);
        }
        let (reference, base) = match &distant {
            Some(region) if start >= far => (region, far - 4),
            _ => (&near, 0),
        };
        let offset = ((start - base) * source.stride) as usize;
        assert_eq!(output.len() as u64, count * source.stride);
        assert_eq!(output, reference[offset..offset + output.len()]);
        assert_eq!(position(&cursor), (finish, source.at(finish), 0));
        let delta = |dim| cursor.usage().get(dim) - before.get(dim);
        let work = delta(Dimension::Work);
        println!("wav {name} stride={} requests={requests} bytes={offered} work={work}", source.stride);
        assert_eq!(requests, if name == "cross-block" { 2 } else { 1 });
        assert_eq!(offered, count * source.stride);
        assert_eq!(delta(Dimension::Windows), requests);
        assert_eq!(cursor.usage().get(Dimension::Offered), peak);
        assert_eq!(work, offered + requests + u64::from(seek));
    }
    let before = cursor.usage();
    assert!(matches!(cursor.seek(REV, source.frames + 1), Err(AccessError::PastEnd)));
    assert_eq!(position(&cursor), (source.frames, source.at(source.frames), 0));
    let work = cursor.usage().get(Dimension::Work) - before.get(Dimension::Work);
    println!("wav past-end requests=0 bytes=0 work={work}");
    assert_eq!(work, 0);
    for dim in [Dimension::Windows, Dimension::Offered] {
        assert_eq!(cursor.usage().get(dim), before.get(dim));
    }
}

#[test]
fn editor_reads() {
    for (tag, bits) in [(1, 8), (1, 16), (1, 24), (1, 32), (3, 32), (3, 64)] {
        for channels in 1..=8 {
            println!("tag={tag} bits={bits} channels={channels}");
            exercise(Recording::new(tag, bits, channels, 8192, false), 8001, false);
        }
        let maximum = u16::MAX / (bits / 8);
        exercise(Recording::new(tag, bits, maximum, 128, false), 109, false);
    }
}

#[test]
fn extensible_reads() {
    for (tag, bits) in [(1, 8), (1, 16), (1, 24), (1, 32), (3, 32), (3, 64)] {
        let maximum = u16::MAX / (bits / 8);
        let minimum = if tag == 3 { bits } else { 1 };
        for valid in minimum..=bits {
            for channels in 1..=8 {
                println!("extensible tag={tag} bits={bits} valid={valid} channels={channels}");
                exercise(Recording::encode(tag, bits, channels, 512, false, Some(valid)), 489, false);
            }
        }
        exercise(Recording::encode(tag, bits, maximum, 128, false, Some(bits)), 109, false);
    }
}

#[test]
fn bw64_pcm() {
    let mut source = Recording::new(1, 24, 2, 8192, true);
    source.header[..4].copy_from_slice(b"BW64");
    exercise(source, 8001, false);
}

#[test]
#[ignore = "release sweep of every nonzero u16 channel count"]
fn all_pcm8_channel_counts() {
    // Repeat a fixed byte pattern over the entire logical recording. The small
    // prime period allows every requested window to use one contiguous slice.
    let max = usize::from(u16::MAX);
    let pattern: Vec<u8> = (0..8 * max + 251).map(|i| (i % 251) as u8).collect();
    let mut scratch = vec![0; max];
    for channels in 1..=u16::MAX {
        let source = Recording::new(1, 8, channels, 8192, false);
        let selection = source.select(0, source.frames);
        let mut cursor = selection.cursor(REV, &mut scratch, Limits::UNLIMITED).unwrap();
        let stride = usize::from(channels);
        for (frame, count, seek) in [(0, 3, false), (3, 5, false), (63, 7, true), (8001, 8, true), (11, 2, true), (13, 5, false), (8191, 1, true)] {
            let before = cursor.usage();
            if seek {
                cursor.seek(REV, frame).unwrap();
            }
            let start = source.at(frame);
            assert_eq!(position(&cursor), (frame, start, 0));
            let phase = ((start - source.at(0)) % 251) as usize;
            let expected = &pattern[phase..phase + stride * count as usize];
            let mut consumed = 0;
            let mut delivered = 0;
            let mut windows = 0;
            while consumed < expected.len() {
                let end = if frame == 63 && consumed == 0 { stride + stride / 2 } else { expected.len() };
                let at = start + consumed as u64;
                let current = frame + (consumed / stride) as u64;
                let delivery =
                    cursor.read(Window { revision: REV, at, bytes: &expected[consumed..end] }, request(current, frame + count - current)).unwrap();
                assert_eq!(delivery.consumed, (end - consumed) as u64);
                for bytes in [delivery.staged, delivery.direct] {
                    assert_eq!(bytes, &expected[delivered..delivered + bytes.len()]);
                    delivered += bytes.len();
                }
                consumed = end;
                windows += 1;
            }
            assert_eq!(delivered, expected.len());
            assert_eq!(position(&cursor), (frame + count, source.at(frame + count), 0));
            let delta = |dim| cursor.usage().get(dim) - before.get(dim);
            assert_eq!(delta(Dimension::Windows), windows);
            assert_eq!(delta(Dimension::Work), consumed as u64 + windows + u64::from(seek));
        }
        assert!(matches!(cursor.seek(REV, 8193), Err(AccessError::PastEnd)));
        assert_eq!(position(&cursor), (8192, source.at(8192), 0));
    }
}

#[test]
fn sparse_rf64() {
    let boundary = 1u64 << 32;
    let far = boundary / 6 - 15;
    let source = Recording::new(1, 24, 2, far + 128, true);
    assert!(source.at(far) < boundary && source.at(far + 8) > boundary);
    exercise(source, far, true);
}

#[test]
fn preserve_partial_on_failure() {
    let source = Recording::new(1, 24, 2, 128, false);
    let selection = source.select(0, 128);
    let mut scratch = [0; 6];
    let mut cursor = selection.cursor(REV, &mut scratch, Limits::UNLIMITED).unwrap();
    let bytes = sequential(&source, 0, 2);
    let split = source.at(0) + 3;
    let partial = cursor.read(Window { revision: REV, at: source.at(0), bytes: &bytes[..3] }, request(0, 2)).unwrap();
    assert!(partial.staged.is_empty() && partial.direct.is_empty());
    let saved = position(&cursor);
    assert_eq!(saved, (0, split, 3));
    assert!(matches!(cursor.seek(REV, 129), Err(AccessError::PastEnd)));
    assert_eq!(position(&cursor), saved);
    let mut output = [0xab; 12];
    let mut append = |revision, tail: &[u8]| -> Result<(), &'static str> {
        let delivery = cursor.read(Window { revision, at: split, bytes: tail }, request(0, 2)).map_err(|error| match error {
            AccessError::Stale => "stale",
            _ => panic!("{error:?}"),
        })?;
        output[..6].copy_from_slice(delivery.staged);
        output[6..].copy_from_slice(delivery.direct);
        Ok(())
    };
    assert_eq!(append(Revision(18), &bytes[3..]), Err("stale"));

    assert_eq!(output, [0xab; 12]);
    assert_eq!(position(&cursor), saved);
    let delivery = cursor.read(Window { revision: REV, at: split, bytes: &bytes[3..] }, request(0, 2)).unwrap();
    assert_eq!(delivery.staged, &bytes[..6]);
    assert_eq!(delivery.direct, &bytes[6..]);
    assert_eq!(position(&cursor), (2, source.at(2), 0));
}

#[test]
fn reuse_cached_block_for_continuation() {
    let source = Recording::encode(1, 24, 2, 2048, false, Some(20));
    let selection = source.select(0, source.frames);
    let mut scratch = [0; 6];
    let mut cursor = selection.cursor(REV, &mut scratch, Limits::UNLIMITED).unwrap();
    let block = 4096;
    let bytes = source.bytes(block, block + 4096);
    let expected = sequential(&source, 800, 808);
    assert!(block < source.at(800) && source.at(808) < block + 4096);
    cursor.seek(REV, 800).unwrap();
    for (frame, count) in [(800, 3), (803, 5)] {
        let delivery = cursor.read(Window { revision: REV, at: block, bytes: &bytes }, request(frame, count)).unwrap();
        let offset = ((frame - 800) * source.stride) as usize;
        let length = (count * source.stride) as usize;
        assert!(delivery.staged.is_empty());
        assert_eq!(delivery.direct, &expected[offset..offset + length]);
        assert_eq!(position(&cursor), (frame + count, source.at(frame + count), 0));
    }
}

#[test]
fn confirmed_short_storage_preserves_pending_frame() {
    let source = Recording::encode(1, 24, 2, 2048, false, Some(20));
    let selection = source.select(0, source.frames);
    let mut scratch = [0; 6];
    let mut cursor = selection.cursor(REV, &mut scratch, Limits::UNLIMITED).unwrap();
    let expected = sequential(&source, 800, 802);
    cursor.seek(REV, 800).unwrap();
    let split = source.at(800) + 3;
    let partial = cursor.read(Window { revision: REV, at: source.at(800), bytes: &expected[..3] }, request(800, 2)).unwrap();
    assert!(partial.staged.is_empty() && partial.direct.is_empty());
    let saved = position(&cursor);
    assert_eq!(saved, (800, split, 3));
    let mut output = [0xab; 12];
    let read_tail = |cursor: &mut Cursor<'_>, output: &mut [u8; 12], tail: &[u8], end| {
        let delivery = cursor.read(Window { revision: REV, at: split, bytes: tail }, Request { confirmed_end: Some(end), ..request(800, 2) })?;
        output[..6].copy_from_slice(delivery.staged);
        output[6..].copy_from_slice(delivery.direct);
        Ok::<(), AccessError>(())
    };
    assert!(matches!(read_tail(&mut cursor, &mut output, &expected[3..5], split + 2), Err(AccessError::ShortStorage { .. })));
    assert_eq!(output, [0xab; 12]);
    assert_eq!(position(&cursor), saved);
    read_tail(&mut cursor, &mut output, &expected[3..], source.at(source.frames)).unwrap();
    assert_eq!(output.as_slice(), expected);
    assert_eq!(position(&cursor), (802, source.at(802), 0));
}
