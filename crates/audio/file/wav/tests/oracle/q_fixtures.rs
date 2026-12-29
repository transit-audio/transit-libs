// Synthetic wire images and sparse segments. No file access.
use super::q_model::*;
use core::ops::Range;

pub const PCM: [u8; 16] = [1, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113];

pub const FLOAT: [u8; 16] = [3, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113];

pub const SAMPLE_CEILING: u64 = 1_048_576;
pub const REFILL: u64 = 65_536;
pub const REVISION: u64 = 0x59a2_781c_0d46_b3ef;

pub fn u16_at(bytes: &mut [u8], offset: usize, n: u16) {
    bytes[offset..offset + 2].copy_from_slice(&n.to_le_bytes());
}

pub fn u32_at(bytes: &mut [u8], offset: usize, n: u32) {
    bytes[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
}

pub fn u64_at(bytes: &mut [u8], offset: usize, n: u64) {
    bytes[offset..offset + 8].copy_from_slice(&n.to_le_bytes());
}

pub fn basic(tag: u16, channels: u16, hz: u32, bits: u16) -> Vec<u8> {
    let mut v = vec![0; 16];
    let stored = bits.div_ceil(8);
    let stride = channels.checked_mul(stored).unwrap_or(0);
    u16_at(&mut v, 0, tag);
    u16_at(&mut v, 2, channels);
    u32_at(&mut v, 4, hz);
    u32_at(&mut v, 8, hz.checked_mul(u32::from(stride)).unwrap_or(0));
    u16_at(&mut v, 12, stride);
    u16_at(&mut v, 14, bits);
    v
}

pub fn extensible(channels: u16, hz: u32, width: u16, valid: u16, mask: u32, subtype: [u8; 16]) -> Vec<u8> {
    let mut v = basic(65534, channels, hz, width);
    v.extend_from_slice(&22u16.to_le_bytes());
    v.extend_from_slice(&valid.to_le_bytes());
    v.extend_from_slice(&mask.to_le_bytes());
    v.extend_from_slice(&subtype);
    v
}

pub fn fact(n: u32) -> Vec<u8> {
    n.to_le_bytes().to_vec()
}

// Each byte depends on its original relative audio position.
// Explicit wrapping is confined to deterministic fixture generation.
pub fn sample_byte(i: u64) -> u8 {
    let a = i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let b = a ^ a.rotate_left(23) ^ (i >> 7);
    (b ^ (b >> 29) ^ (b >> 51) ^ 0xb6) as u8
}

pub fn samples(n: usize) -> Vec<u8> {
    (0..n).map(|i| sample_byte(i as u64)).collect()
}

#[derive(Clone, Debug)]
pub struct Image {
    pub base: u64,
    pub bytes: Vec<u8>,
    pub chunks: Vec<Chunk>,
    pub family: Family,
}

impl Image {
    pub fn new(base: u64, family: Family) -> Self {
        let mut bytes = family.id().to_vec();
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        Self { base, bytes, chunks: Vec::new(), family }
    }

    pub fn push(&mut self, id: Id, payload: &[u8], pad: u8) -> usize {
        let size = u32::try_from(payload.len()).unwrap();
        let h = self.base + self.bytes.len() as u64;
        let e = h + 8 + u64::from(size);
        let occurrence = self.chunks.iter().filter(|c| c.id == id).count() as u64;
        self.bytes.extend_from_slice(&id);
        self.bytes.extend_from_slice(&size.to_le_bytes());
        self.bytes.extend_from_slice(payload);
        if size & 1 != 0 {
            self.bytes.push(pad);
        }
        self.chunks.push(Chunk {
            id,
            occurrence,
            header: h..h + 8,
            payload: h + 8..e,
            pad: (size & 1 != 0).then_some(e..e + 1),
            raw: size,
            origin: Origin::Inline(h + 4),
        });
        self.chunks.len() - 1
    }

    pub fn finish(&mut self) {
        let n = u32::try_from(self.bytes.len() - 8).unwrap();
        u32_at(&mut self.bytes, 4, n);
    }

    pub fn end(&self) -> u64 {
        self.base.checked_add(self.bytes.len() as u64).unwrap()
    }

    pub fn audio(&self) -> Range<u64> {
        self.chunks.iter().find(|c| c.id == *b"data").unwrap().payload.clone()
    }

    pub fn relative(&self, absolute: u64) -> usize {
        usize::try_from(absolute.checked_sub(self.base).unwrap()).unwrap()
    }

    pub fn escape(&mut self, index: usize, origin: Origin) {
        let at = self.relative(self.chunks[index].header.start + 4);
        u32_at(&mut self.bytes, at, ESC);
        self.chunks[index].raw = ESC;
        self.chunks[index].origin = origin;
    }

    pub fn wire(&self, r: Range<u64>) -> &[u8] {
        &self.bytes[self.relative(r.start)..self.relative(r.end)]
    }
}

pub fn simple(base: u64, fmt: Vec<u8>, audio: &[u8], count: Option<u32>) -> Image {
    let mut f = Image::new(base, Family::Riff);
    f.push(*b"fmt ", &fmt, 0);
    if let Some(n) = count {
        f.push(*b"fact", &fact(n), 0);
    }
    f.push(*b"data", audio, 0xc7);
    f.finish();
    f
}

pub fn pcm(base: u64, channels: u16, bits: u16, n: usize) -> Image {
    let stride = usize::from(channels) * usize::from(bits.div_ceil(8));
    simple(base, basic(1, channels, 48_000, bits), &samples(stride * n), None)
}

pub fn decorated() -> Image {
    let mut f = Image::new(101, Family::Riff);
    f.push(*b"J!01", &[0x31, 0x44, 0x92], 0xae);
    f.push(*b"fmt ", &basic(1, 1, 32_000, 8), 0);
    f.push(*b"J!01", &[0x55, 0x15], 0);
    f.push(*b"data", &[0x09, 0x81, 0xff, 0x00, 0x37], 0x9b);
    f.push(*b"smpl", &[0xfe, 0x47, 0x01], 0x6c);
    f.push(*b"J!01", &[], 0);
    f.finish();
    f
}

pub fn ds_payload(form: u64, data: u64, count_space: u64, entries: &[(Id, u64)]) -> Vec<u8> {
    let mut v = Vec::new();
    for n in [form, data, count_space] {
        v.extend_from_slice(&n.to_le_bytes());
    }
    v.extend_from_slice(&u32::try_from(entries.len()).unwrap().to_le_bytes());
    for (id, size) in entries {
        v.extend_from_slice(id);
        v.extend_from_slice(&size.to_le_bytes());
    }
    v
}

pub fn extended(family: Family, count_space: u64, entries: &[(Id, u64)], escaped_chunks: &[(Id, Vec<u8>)], raw_fact: Option<u32>) -> Image {
    assert!(family != Family::Riff);
    let mut f = Image::new(17, family);
    let d = ds_payload(0, 12, count_space, entries);
    f.push(*b"ds64", &d, 0);
    f.push(*b"fmt ", &basic(1, 2, 8_000, 16), 0);
    if let Some(n) = raw_fact {
        f.push(*b"fact", &fact(n), 0);
    }
    for (id, bytes) in escaped_chunks {
        let i = f.push(*id, bytes, 0x85);
        let j = entries.iter().position(|e| e.0 == *id);
        let origin = if let Some(j) = j {
            Origin::Table { index: j as u32, offset: f.base + 52 + 12 * j as u64 }
        } else {
            Origin::Inline(f.chunks[i].header.start + 4)
        };
        // The synthetic image records physical placement even when an
        // assignment is impossible. Invalid origins are never expectations.
        f.escape(i, origin);
    }
    let i = f.push(*b"data", &samples(12), 0);
    f.escape(i, Origin::Dedicated(f.base + 28));
    let n = f.bytes.len() as u64 - 8;
    u32_at(&mut f.bytes, 4, ESC);
    u64_at(&mut f.bytes, 20, n);
    f
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub start: u64,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Sparse {
    pub base: u64,
    pub end: u64,
    pub audio: Range<u64>,
    pub segments: Vec<Segment>,
}

impl Sparse {
    pub fn extended(base: u64, audio_bytes: u64) -> Self {
        let mut head = Vec::new();
        head.extend_from_slice(b"RF64");
        head.extend_from_slice(&ESC.to_le_bytes());
        head.extend_from_slice(b"WAVEds64");
        head.extend_from_slice(&28u32.to_le_bytes());
        head.extend_from_slice(&ds_payload(0, audio_bytes, audio_bytes, &[]));
        head.extend_from_slice(b"fmt ");
        head.extend_from_slice(&16u32.to_le_bytes());
        head.extend_from_slice(&basic(1, 1, 1, 8));
        head.extend_from_slice(b"data");
        head.extend_from_slice(&ESC.to_le_bytes());
        assert_eq!(head.len(), 80);
        let start = base.checked_add(80).unwrap();
        let audio_end = start.checked_add(audio_bytes).unwrap();
        let mut tail = Vec::new();
        if audio_bytes & 1 != 0 {
            tail.push(0xd1);
        }
        tail.extend_from_slice(b"late");
        tail.extend_from_slice(&2u32.to_le_bytes());
        tail.extend_from_slice(&[0xa7, 0xd3]);
        let end = audio_end.checked_add(tail.len() as u64).unwrap();
        u64_at(&mut head, 20, end - base - 8);
        Self { base, end, audio: start..audio_end, segments: vec![Segment { start: base, bytes: head }, Segment { start: audio_end, bytes: tail }] }
    }
}

pub fn intersects(a: &Range<u64>, b: &Range<u64>) -> bool {
    a.start < a.end && b.start < b.end && a.start < b.end && b.start < a.end
}

pub fn schedule(base: u64, end: u64, step: u64) -> Vec<Range<u64>> {
    assert!(step > 0);
    let mut v = Vec::new();
    let mut at = base;
    while at < end {
        let next = at.saturating_add(step).min(end);
        v.push(at..next);
        at = next;
    }
    v
}

pub fn cuts(base: u64, end: u64, at: u64) -> Vec<Range<u64>> {
    assert!(base <= at && at <= end);
    [base..at, at..end].into_iter().filter(|r| !r.is_empty()).collect()
}
