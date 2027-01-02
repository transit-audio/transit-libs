//! Independent process-failure model. The adapter models trusted binding evidence
//! with a distinct sentinel digest and strict inspection with a scripted verdict.
//! All expected bytes come from the wire tables, including both header versions.

use Object::{Audio, Output, Slots};
use transit_audio_file_wav::writer::{self, recovery::*};
use writer::{Encoding::*, Format, Planes};

const BASE: [u64; 2] = [13, 256];
const DIGEST: [u8; 32] = [0xd3; 32];
const UNKNOWN: History = History { ack: Ack::Unknown, pending: Pending::Unknown };

fn binding(encoding: writer::Encoding) -> Binding {
    Binding {
        id: *b"0123456789abcdef",
        generation: 0x0102_0304_0506_0708,
        digest: DIGEST,
        format: Format { rate: 48000, channels: 1, mask: None, encoding },
        limits: writer::Limits { frames: 32, block_frames: 16, extent: 4096, samples: 256, requests: 128, bytes: 8192, work: 9000 },
        max: 8,
        bases: BASE,
    }
}

fn stride(f: Format) -> u16 {
    let width = match f.encoding {
        Pcm16 => 2,
        Pcm24 => 3,
        Pcm32 | Float32 => 4,
    };
    width * f.channels
}

fn header(f: Format, frames: u32) -> Vec<u8> {
    let classic = f.encoding == Pcm16 && f.mask.is_none() && f.channels <= 2;
    let float = f.encoding == Float32;
    let bytes = frames * u32::from(stride(f));
    let mut v = b"RIFF....WAVEJUNK\x1c\0\0\0".to_vec();
    v.resize(48, 0);
    v.extend(b"fmt ");
    v.extend(if classic { 16_u32 } else { 40 }.to_le_bytes());
    v.extend(if classic { 1_u16 } else { 65534 }.to_le_bytes());
    v.extend(f.channels.to_le_bytes());
    v.extend(f.rate.to_le_bytes());
    v.extend((f.rate * u32::from(stride(f))).to_le_bytes());
    v.extend(stride(f).to_le_bytes());
    let bits = stride(f) * 8 / f.channels;
    v.extend(bits.to_le_bytes());
    if !classic {
        v.extend([22, 0]);
        v.extend(bits.to_le_bytes());
        v.extend(f.mask.unwrap_or_default().to_le_bytes());
        v.extend(if float { 3_u32 } else { 1 }.to_le_bytes());
        v.extend([0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
    }
    if float {
        v.extend(b"fact\x04\0\0\0");
        v.extend(frames.to_le_bytes());
    }
    v.extend(b"data");
    v.extend(bytes.to_le_bytes());
    let riff = v.len() as u32 - 8 + bytes + bytes % 2;
    v[4..8].copy_from_slice(&riff.to_le_bytes());
    v
}

fn crc(body: &[u8]) -> u32 {
    let mut state = u32::MAX;
    for byte in body {
        state ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = 0_u32.wrapping_sub(state & 1);
            state = (state >> 1) ^ (0x82f6_3b78 & mask);
        }
    }
    !state
}

fn seal(slot: &mut [u8]) {
    let check = crc(&slot[..92]);
    slot[92..96].copy_from_slice(&check.to_le_bytes());
}

fn wire(b: Binding, sequence: u64, frames: u64) -> Vec<u8> {
    let end = header(b.format, 0).len() as u64 + frames * u64::from(stride(b.format));
    let mut v = b"WRCP\x01\0\x61\0".to_vec();
    v.extend(b.id);
    v.extend(b.generation.to_le_bytes());
    v.extend(b.digest);
    v.extend(sequence.to_le_bytes());
    v.extend(frames.to_le_bytes());
    v.extend(end.to_le_bytes());
    v.extend(b.max.to_le_bytes());
    v.extend([0, 0, 0, 0, 0xa5]);
    seal(&mut v);
    v
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Op {
    Read(Object, u64, usize),
    Write(Object, u64, usize),
    Resize(u64),
    Inspect(Format, u64),
    Register,
}
use Op::*;

#[derive(Clone, Copy, Debug)]
enum Injection {
    Fail,
    Short,
    Over,
    LostReply,
    Corrupt,
}

#[derive(Clone)]
struct Ram {
    audio: Vec<u8>,
    slots: Vec<u8>,
    output: Vec<u8>,
    ops: Vec<Op>,
    inject: Option<(usize, Injection)>,
    chunk: usize,
    capacity: u64,
    registry: Creation,
    confirmation: Option<(Creation, bool)>,
    audio_len: Option<Option<u64>>,
    short_output: bool,
    evidence: Continuity,
    late: Option<Continuity>,
    qualified: bool,
    matches: bool,
    reservation: Option<(u128, u128)>,
    funded: bool,
}

impl Ram {
    fn new() -> Self {
        Self {
            audio: vec![],
            slots: vec![0xbc; 353],
            output: vec![0xcc; 512],
            ops: vec![],
            inject: None,
            chunk: usize::MAX,
            capacity: 4096,
            registry: Creation::Unfinished,
            confirmation: None,
            audio_len: None,
            short_output: false,
            evidence: Continuity::Established,
            late: None,
            qualified: true,
            matches: true,
            reservation: None,
            funded: true,
        }
    }

    fn bytes(&mut self, object: Object) -> &mut Vec<u8> {
        match object {
            Audio => &mut self.audio,
            Slots => &mut self.slots,
            Output => &mut self.output,
        }
    }

    fn slot(&mut self, i: usize) -> &mut [u8] {
        let start = BASE[i] as usize;
        &mut self.slots[start..start + 97]
    }

    fn log(&mut self, op: Op) -> Option<Injection> {
        let index = self.ops.len();
        self.ops.push(op);
        self.inject.filter(|(target, _)| *target == index).map(|(_, fault)| fault)
    }

    fn start(&mut self, b: Binding) -> Result<Recording<Adapter<'_>>, Failure> {
        Recording::create(Adapter(self), b, &header(b.format, 0), DIGEST)
    }

    fn run(&mut self, b: Binding, history: History) -> Result<Report, Failure> {
        recover(&mut Adapter(self), b, &header(b.format, 0), DIGEST, history, &mut [0; 8])
    }
}

struct Adapter<'a>(&'a mut Ram);

impl Store for Adapter<'_> {
    fn exclusive(&self) -> bool {
        self.0.qualified
    }
    fn continuity(&self) -> Continuity {
        self.0.evidence
    }
    fn bound(&self, _: &Binding) -> bool {
        self.0.matches
    }
    fn creation(&self, _: &Binding) -> Creation {
        self.0.registry
    }
    fn confirm_creation(&mut self, _: &Binding) -> bool {
        if self.0.log(Register).is_some() {
            return false;
        }
        let (registry, reply) = self.0.confirmation.unwrap_or((Creation::Complete, true));
        self.0.registry = registry;
        reply
    }
    fn reserve(&mut self, requests: u128, bytes: u128) -> bool {
        assert_eq!(self.0.reservation.replace((requests, bytes)), None);
        self.0.funded
    }
    fn len(&self, object: Object) -> Option<u64> {
        Some(match object {
            Audio if self.0.audio.len() > 80 && self.0.audio_len.is_some() => return self.0.audio_len.flatten(),
            Audio => self.0.audio.len(),
            Slots => self.0.slots.len(),
            Output => self.0.output.len() - usize::from(self.0.short_output && self.0.ops.iter().any(|op| matches!(op, Resize(_)))),
        } as u64)
    }
    fn read(&mut self, object: Object, offset: u64, dst: &mut [u8]) -> Option<usize> {
        assert!(!dst.is_empty());
        let injection = self.0.log(Read(object, offset, dst.len()));
        let n = match injection {
            Some(Injection::Fail) => return None,
            Some(Injection::Over) => return Some(dst.len() + 1),
            Some(Injection::Short) => return Some(0),
            _ => dst.len().min(self.0.chunk),
        };
        let start = offset as usize;
        dst[..n].copy_from_slice(self.0.bytes(object).get(start..start + n)?);
        if matches!(injection, Some(Injection::Corrupt)) {
            dst[0] ^= 1;
        }
        Some(n)
    }
    fn write(&mut self, object: Object, offset: u64, src: &[u8]) -> Option<usize> {
        assert!(!src.is_empty());
        let injection = self.0.log(Write(object, offset, src.len()));
        let n = match injection {
            Some(Injection::Fail) => return None,
            Some(Injection::Short) => src.len() - 1,
            _ => src.len(),
        };
        let dst = self.0.bytes(object);
        let start = offset as usize;
        dst.resize(dst.len().max(start + n), 0);
        dst[start..start + n].copy_from_slice(&src[..n]);
        match injection {
            Some(Injection::LostReply) => None,
            Some(Injection::Over) => Some(n + 1),
            _ => Some(n),
        }
    }
    fn output_capacity(&self) -> u64 {
        self.0.capacity
    }
    fn set_output_len(&mut self, bytes: u64) -> bool {
        if self.0.log(Resize(bytes)).is_some() {
            return false;
        }
        self.0.output.resize(bytes as usize, 0);
        true
    }
    fn inspected(&mut self, format: Format, frames: u64) -> bool {
        if let Some(late) = self.0.late {
            self.0.evidence = late;
        }
        self.0.log(Inspect(format, frames)).is_none()
    }
}

// Fully synthetic originals. Neither the recorder nor its template helper
// participates in setting up selector and reconstruction tests.
fn source(b: Binding, payload: &[u8], count: u64) -> Ram {
    let mut m = Ram::new();
    m.registry = Creation::Complete;
    m.audio = vec![0x77; header(b.format, 0).len()];
    m.audio.extend(payload);
    m.slot(0).copy_from_slice(&wire(b, 0, 0));
    m.slot(1).copy_from_slice(&wire(b, 1, count));
    m
}

#[test]
fn example_record_acknowledge_and_reconstruct() {
    let b = binding(Pcm24);
    let mut m = Ram::new();
    let mut r = m.start(b).unwrap();
    let size = r.fit(3).unwrap();
    r.append(Planes::I32(&[&[-8388608, -1, 8388607]]), &mut [0; 9]).unwrap();
    r.acknowledge(3).unwrap();
    assert_eq!(r.finish().unwrap(), size);
    assert_eq!(size.bytes, 114);
    let history = History { ack: Ack::Exact(3), pending: Pending::None };
    let store = r.into_inner().0;
    assert_eq!(store.slot(0), wire(b, 0, 0));
    assert_eq!(store.slot(1), wire(b, 1, 3));
    let report = store.run(b, history).unwrap();
    assert!(report.certified);
    assert_eq!(report.history, history);
    assert_eq!(report.exposure, Exposure::Whole);
    assert_eq!((report.frames, report.end, report.verified_len), (3, 113, 114));
    assert_eq!((report.source_len, report.suffix_bytes, report.remainder), (114, 1, 1));
    let mut expected = header(b.format, 3);
    expected.extend([0, 0, 128, 255, 255, 255, 255, 255, 127, 0]);
    assert_eq!(store.audio, expected);
    assert_eq!(store.output, expected);
}

#[test]
fn layouts_and_literal_words() {
    assert_eq!(crc(b"123456789"), 0xe306_9283);
    let words = [0x8000_0000_u32, 0x7f80_0000, 0xff80_0000, 0x7f80_0001, 0xffc1_2399, 1];
    let floats = words.map(f32::from_bits);
    for (encoding, mask, planes, bytes) in [
        (Pcm16, None, Planes::I16(&[&[1, -2], &[3, -4]]), vec![1, 0, 3, 0, 254, 255, 252, 255]),
        (Pcm16, Some(0), Planes::I16(&[&[-32768]]), vec![0, 128]),
        (Pcm24, None, Planes::I32(&[&[-2]]), vec![254, 255, 255]),
        (Pcm32, Some(1), Planes::I32(&[&[i32::MIN, i32::MAX]]), vec![0, 0, 0, 128, 255, 255, 255, 127]),
        (Float32, None, Planes::F32(&[&floats]), words.into_iter().flat_map(u32::to_le_bytes).collect()),
    ] {
        let mut b = binding(encoding);
        b.format.mask = mask;
        if encoding == Pcm16 && mask.is_none() {
            b.format.channels = 2;
        }
        let f = b.format;
        let (raw, h) = template(f).unwrap();
        assert_eq!(&raw[..h], header(f, 0));
        assert!(raw[h..].iter().all(|&byte| byte == 0));
        let frames = bytes.len() as u64 / u64::from(stride(f));
        let mut m = Ram::new();
        let mut r = m.start(b).unwrap();
        r.append(planes, &mut [0; 128]).unwrap();
        let store = r.into_inner().0;
        assert_eq!(store.slot(1), wire(b, 1, frames));
        assert_eq!(&store.audio[..h], header(f, 0));
        store.audio[..h].fill(0xee);
        store.audio.resize(5000, 0x55);
        store.chunk = 1;
        let report = store.run(b, UNKNOWN).unwrap();
        let mut expected = header(f, frames as u32);
        expected.extend(bytes);
        let extra = 5000 - expected.len() as u64;
        assert_eq!(report.suffix_bytes, extra);
        assert_eq!(report.suffix_frames, extra / u64::from(stride(f)));
        if expected.len() % 2 == 1 {
            expected.push(0);
        }
        assert_eq!(store.output, expected);
        assert!(store.ops.contains(&Inspect(f, frames)));
    }
}

#[test]
fn initialization_readback_and_registry() {
    let b = binding(Pcm16);
    let mut good = Ram::new();
    assert_eq!(good.start(b).unwrap().accepted(), 0);
    assert_eq!(good.reservation, Some((100, 3427)));
    assert_eq!(good.slot(0), wire(b, 0, 0));
    assert_eq!(good.slot(1), [0; 97]);
    assert!(good.slots[110..256].iter().all(|&x| x == 0xbc));
    assert_eq!(good.ops.last(), Some(&Register));
    let writes: Vec<_> = good.ops.iter().copied().filter(|op| matches!(op, Write(..))).collect();
    assert_eq!(writes, [Write(Audio, 0, 80), Write(Slots, 13, 97), Write(Slots, 256, 97), Write(Slots, 13, 96), Write(Slots, 109, 1),]);
    let publish = good.ops.iter().position(|op| op == &Write(Slots, 13, 96)).unwrap();
    let mut before = [0; 3];
    let mut after = 0;
    for (index, &op) in good.ops.iter().enumerate() {
        let mut broken = Ram::new();
        broken.inject = Some((index, Injection::Fail));
        let err = broken.start(b).err().unwrap();
        if matches!(op, Write(Slots, 13, 96) | Write(Slots, 109, 1)) {
            assert_eq!(err, Failure::Refused(Stage::Publish));
        }
        assert_eq!(broken.registry, Creation::Unfinished);
        assert_eq!(broken.run(b, UNKNOWN), Err(Failure::Unfinished));
        if let Read(object, offset, n) = op {
            if index < publish {
                let region = match object {
                    Audio => 0,
                    Slots if offset < BASE[1] => 1,
                    Slots => 2,
                    Output => unreachable!(),
                };
                before[region] += n;
            } else if object == Slots && offset < BASE[1] {
                after += n;
            }
            let mut bad = Ram::new();
            bad.inject = Some((index, Injection::Corrupt));
            assert!(bad.start(b).is_err());
            assert_eq!(bad.registry, Creation::Unfinished);
        }
    }
    assert_eq!(before, [80, 97, 97]);
    assert!(after >= 97);
    good.slot(1)[0] = 33;
    good.ops.clear();
    let zero = good.run(b, UNKNOWN).unwrap();
    assert_eq!(zero.frames, 0);
    assert_eq!(good.output, header(b.format, 0));
    assert!(!good.ops.iter().any(|op| matches!(op, Read(Slots, 256..=351, _))));
}

#[test]
fn preflight_precedes_io() {
    let b = binding(Pcm16);
    for stage in [
        Stage::Ownership,
        Stage::Continuity,
        Stage::Identity,
        Stage::Id,
        Stage::Generation,
        Stage::Maximum,
        Stage::Template,
        Stage::Digest,
        Stage::Bases,
        Stage::Reserve,
    ] {
        let mut m = Ram::new();
        let mut key = b;
        let mut original = header(b.format, 0);
        let mut verified = DIGEST;
        match stage {
            Stage::Ownership => m.qualified = false,
            Stage::Continuity => m.evidence = Continuity::Contradicted,
            Stage::Identity => m.matches = false,
            Stage::Id => key.id.fill(0),
            Stage::Generation => key.generation = 0,
            Stage::Maximum => key.max = 17,
            Stage::Template => original[20] = 1,
            Stage::Digest => verified[31] ^= 1,
            Stage::Bases => key.bases[1] = 109,
            Stage::Reserve => m.funded = false,
            _ => unreachable!(),
        }
        assert_eq!(Recording::create(Adapter(&mut m), key, &original, verified).err(), Some(Failure::Refused(stage)));
        if stage != Stage::Reserve {
            m.registry = Creation::Complete;
            assert_eq!(recover(&mut Adapter(&mut m), key, &original, verified, UNKNOWN, &mut [0; 2]), Err(Failure::Refused(stage)));
        }
        assert!(m.ops.is_empty());
    }
    for registry in [Creation::Unknown, Creation::Complete] {
        let mut m = Ram::new();
        m.registry = registry;
        assert!(m.start(b).is_err());
        if registry == Creation::Unknown {
            assert_eq!(m.run(b, UNKNOWN), Err(Failure::Refused(Stage::Registry)));
        }
        assert!(m.ops.is_empty());
    }
    let mut big = b;
    big.max = u32::MAX;
    big.limits.block_frames = u64::from(u32::MAX);
    big.limits.frames = u64::MAX;
    let mut m = Ram::new();
    assert_eq!(m.start(big).unwrap().accepted(), 0);
    let count = u128::from(u64::MAX);
    assert_eq!(m.reservation, Some((4 + 3 * count, 291 + 98 * count)));
}

const ONE: Planes<'static> = Planes::I16(&[&[7]]);
const TWO: Planes<'static> = Planes::I16(&[&[-1, 12]]);

#[test]
fn retry_hold_delivery_and_exact_audio_budget() {
    let mut b = binding(Pcm16);
    b.max = 1;
    b.limits.frames = 1;
    b.limits.requests = 4;
    b.limits.bytes = 94;
    b.limits.samples = 1;
    b.limits.work = 99;
    b.limits.extent = 82;
    let mut m = Ram::new();
    let mut r = m.start(b).unwrap();
    let mut buf = [0; 4];
    assert!(r.acknowledge(0).is_err());
    r.append(Planes::I16(&[&[]]), &mut buf).unwrap();
    let err = r.append(TWO, &mut buf).unwrap_err();
    assert_eq!(r.finish().unwrap_err(), err);
    assert_eq!(r.append(ONE, &mut buf).unwrap_err(), err);
    assert!(r.retry_append(1, ONE, &mut buf).is_err());
    assert_eq!(r.accepted(), 0);
    r.retry_append(0, ONE, &mut buf).unwrap();
    assert_eq!(r.accepted(), 1);
    let cost = r.cost();
    assert!(r.finish().is_err());
    assert_eq!(r.acknowledge(2), Err(Failure::Refused(Stage::State)));
    assert_eq!(r.cost(), cost);
    r.acknowledge(1).unwrap();
    assert!(r.acknowledge(1).is_err());
    assert_eq!(r.finish().unwrap().bytes, 82);
    assert_eq!(r.cost(), writer::Cost { requests: 4, bytes: 94, samples: 1, work: 99 });
    assert_eq!(m.slot(1), wire(b, 1, 1));
    b.limits.work -= 1;
    let mut short = Ram::new();
    let mut r = short.start(b).unwrap();
    assert!(r.append(ONE, &mut buf).is_err());
    assert_eq!(short.slot(1), [0; 97]);
    assert_eq!(short.audio.len(), 80);
    let mut fresh = Ram::new();
    let mut r = fresh.start(binding(Pcm16)).unwrap();
    assert!(r.retry_append(0, ONE, &mut buf).is_err());
    assert!(r.append(ONE, &mut buf).is_err());
    r.retry_append(0, ONE, &mut buf).unwrap();
}

#[test]
fn receipt_refusal_requires_explicit_retry() {
    let second = Planes::I16(&[&[8]]);
    let third = Planes::I16(&[&[9]]);
    let empty = Planes::I16(&[&[]]);
    let state = Failure::Refused(Stage::State);
    for retry in [false, true] {
        let mut m = Ram::new();
        let mut r = m.start(binding(Pcm16)).unwrap();
        let mut buf = [0; 2];
        r.append(ONE, &mut buf).unwrap();
        let cost = r.cost();
        let refused = if retry { r.retry_append(1, second, &mut buf) } else { r.append(second, &mut buf) };
        assert_eq!(refused, Err(state));
        assert_eq!(r.acknowledge(2), Err(state));
        r.acknowledge(1).unwrap();
        assert_eq!(r.append(third, &mut buf), Err(state));
        assert_eq!(r.finish(), Err(state));
        assert_eq!(r.cost(), cost);
        assert!(r.retry_append(0, second, &mut buf).is_err());
        let _ = r.retry_append(1, empty, &mut buf);
        assert_eq!(r.finish(), Err(state));
        assert!(r.retry_append(1, second, &mut []).is_err());
        assert_eq!(r.append(third, &mut buf), Err(state));
        assert_eq!(r.accepted(), 1);
        r.retry_append(1, second, &mut buf).unwrap();
        r.acknowledge(2).unwrap();
        r.append(third, &mut buf).unwrap();
        r.acknowledge(3).unwrap();
        assert_eq!(r.finish().unwrap().bytes, 86);
        assert_eq!(&m.audio[80..], &[7, 0, 8, 0, 9, 0]);
        assert_eq!(m.ops.iter().filter(|op| matches!(op, Write(Audio, 80.., _))).count(), 3);
    }
    let mut m = Ram::new();
    let mut r = m.start(binding(Pcm16)).unwrap();
    r.append(ONE, &mut [0; 2]).unwrap();
    assert_eq!(r.append(empty, &mut []), Err(state));
    assert_eq!(r.retry_append(1, empty, &mut []), Err(state));
    r.acknowledge(1).unwrap();
    r.finish().unwrap();
}

#[test]
fn creation_and_publication_require_independent_confirmation() {
    let b = binding(Pcm16);
    for result in [(Creation::Complete, false), (Creation::Unfinished, true)] {
        let mut m = Ram::new();
        m.confirmation = Some(result);
        assert_eq!(m.start(b).err(), Some(Failure::Refused(Stage::Registry)));
        assert_eq!(m.ops.last(), Some(&Register));
    }
    let mut m = Ram::new();
    m.evidence = Continuity::Unknown;
    assert_eq!(m.start(b).err(), Some(Failure::Refused(Stage::Continuity)));
    assert!(m.ops.is_empty());
    for length in [None, Some(81)] {
        let mut m = Ram::new();
        m.audio_len = Some(length);
        let mut r = m.start(b).unwrap();
        assert!(r.append(ONE, &mut [0; 2]).is_err());
        assert_eq!(r.accepted(), 0);
        assert_eq!(m.audio.len(), 82);
        assert_eq!(m.slot(1), [0; 97]);
        assert_eq!(m.ops.last(), Some(&Write(Audio, 80, 2)));
    }
    let mut m = source(b, &[7, 0], 1);
    m.short_output = true;
    assert!(matches!(m.run(b, UNKNOWN), Err(Failure::Refused(_))));
    assert!(m.ops.contains(&Resize(82)));
}

#[test]
fn creation_boundaries_and_transaction_maximum() {
    let b = binding(Pcm16);
    let mut small = b;
    small.limits.extent = 79;
    for (key, stage) in
        [(Binding { bases: [13, u64::MAX - 96], ..b }, Stage::Bases), (Binding { max: 0, ..b }, Stage::Maximum), (small, Stage::Extent)]
    {
        let mut m = Ram::new();
        assert_eq!(m.start(key).err(), Some(Failure::Refused(stage)));
        assert!(m.ops.is_empty());
        m.registry = Creation::Complete;
        assert_eq!(m.run(key, UNKNOWN), Err(Failure::Refused(stage)));
    }
    let mut m = Ram::new();
    let touching = Binding { bases: [13, 110], max: 4, ..b };
    let mut r = m.start(touching).unwrap();
    assert!(r.append(Planes::I16(&[&[1; 5]]), &mut [0; 10]).is_err());
    assert_eq!(r.accepted(), 0);
    r.retry_append(0, Planes::I16(&[&[1; 4]]), &mut [0; 8]).unwrap();
    r.acknowledge(4).unwrap();
    assert_eq!(m.run(touching, UNKNOWN).unwrap().frames, 4);
}

#[test]
fn pending_must_match_boundary_and_fit_creation_limit() {
    let mut b = binding(Pcm16);
    b.limits.frames = 6;
    let mut m = source(b, &[0; 12], 6);
    m.slot(0).copy_from_slice(&wire(b, 2, 4));
    m.slot(1).copy_from_slice(&wire(b, 3, 6));
    for start in [4, 6] {
        let h = History { ack: Ack::Exact(start), pending: Pending::Append { start, frames: 1 } };
        assert_eq!(issue(&mut m, b, h).fault, Fault::Pending);
    }
    let h = History { ack: Ack::Exact(4), pending: Pending::Append { start: 4, frames: 2 } };
    let report = m.run(b, h).unwrap();
    assert!(report.certified);
    assert_eq!(report.salvage, None);
    assert_eq!(report.exposure, Exposure::Whole);
}

fn unverified(report: Report, history: History, continuity: Continuity) -> Salvage {
    assert!(!report.certified);
    assert_eq!(report.exposure, Exposure::Unverified);
    assert_eq!(report.history, history);
    assert_eq!(report.continuity, continuity);
    report.salvage.unwrap()
}

#[test]
fn pending_start_survives_loss_of_the_newest_publication() {
    let mut b = binding(Pcm16);
    b.max = 4;
    b.limits.frames = 7;
    // Two one-frame appends were delivered, then a third was logged.
    // Roll back the slots to sequences zero and one, or damage sequence two.
    for damaged in [false, true] {
        let mut original = source(b, &[7, 0, 8, 0, 9, 0], 1);
        if damaged {
            original.slot(0).copy_from_slice(&wire(b, 2, 2));
            original.slot(0)[92] ^= 1;
        }
        for ack in [Ack::Unknown, Ack::AtLeast(1), Ack::Exact(2)] {
            let h = History { ack, pending: Pending::Append { start: 2, frames: 1 } };
            let mut m = original.clone();
            let report = m.run(b, h).unwrap();
            let loss = unverified(report, h, Continuity::Established);
            assert_eq!((report.record_slot, report.sequence, report.frames), (1, 1, 1));
            assert_eq!((report.end, report.verified_len, report.suffix_bytes), (82, 82, 4));
            assert_eq!((loss.claimed_frames, loss.short_frames, loss.pending_ahead), (1, 0, 1));
            assert_eq!(loss.acknowledged_loss, (ack == Ack::Exact(2)).then_some(AcknowledgedLoss::Exact(1)));
            if damaged {
                assert_eq!(loss.damaged, Some(loss.issue));
                assert_eq!((loss.issue.slot, loss.issue.fault), (Some(0), Fault::Crc));
            } else {
                assert_eq!(loss.damaged, None);
                assert_eq!(loss.issue.fault, if ack == Ack::Exact(2) { Fault::Acknowledgment } else { Fault::Pending });
            }
            let mut expected = header(b.format, 1);
            expected.extend([7, 0]);
            assert_eq!(m.output, expected);
            assert_eq!(m.audio, original.audio);
            assert_eq!(m.slots, original.slots);
        }
        for (ack, start, frames) in
            [(Ack::Unknown, 2, 0), (Ack::AtLeast(1), 2, 5), (Ack::Unknown, 6, 2), (Ack::Exact(1), 2, 1), (Ack::Exact(3), 2, 1)]
        {
            let mut m = original.clone();
            let h = History { ack, pending: Pending::Append { start, frames } };
            assert!(matches!(m.run(b, h), Err(Failure::Slot(_))));
            assert!(!m.ops.iter().any(|op| matches!(op, Write(..) | Resize(_))));
        }
    }
}

#[test]
fn pending_distance_uses_recorded_frames_before_audio_truncation() {
    let b = binding(Pcm16);
    for start in [3, 5] {
        let mut m = source(b, &[7, 0, 8], 3);
        let h = History { ack: Ack::Unknown, pending: Pending::Append { start, frames: 1 } };
        let report = m.run(b, h).unwrap();
        let loss = unverified(report, h, Continuity::Established);
        assert_eq!((report.frames, report.remainder), (1, 1));
        assert_eq!((loss.claimed_frames, loss.short_frames), (3, 2));
        assert_eq!(loss.pending_ahead, start - 3);
        assert_eq!(loss.acknowledged_loss, None);
    }
}

#[test]
fn discrepancies_survive_reconstruction_independently() {
    let b = binding(Pcm24);
    let audio = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19];
    for continuity in [Continuity::Established, Continuity::Unknown] {
        for damaged in [false, true] {
            for short in [false, true] {
                for ack in [Ack::Unknown, Ack::Exact(7), Ack::AtLeast(7)] {
                    let h = History { ack, pending: Pending::None };
                    let payload = if short { &audio[..11] } else { &audio[..] };
                    let mut m = source(b, payload, 5);
                    m.evidence = continuity;
                    if damaged {
                        m.slot(0).copy_from_slice(&wire(b, 2, 6));
                        m.slot(0)[92] ^= 1;
                    }
                    let original = m.clone();
                    let report = m.run(b, h).unwrap();
                    let frames = if short { 3 } else { 5 };
                    let bytes = frames * 3;
                    let suffix = payload.len() as u64 - bytes;
                    assert_eq!((report.record_slot, report.sequence, report.frames), (1, 1, frames));
                    assert_eq!((report.source_len, report.end, report.verified_len), (104 + bytes + suffix, 104 + bytes, 105 + bytes));
                    assert_eq!((report.suffix_bytes, report.suffix_frames, report.remainder), (suffix, suffix / 3, suffix % 3));
                    let mut expected = header(b.format, frames as u32);
                    expected.extend(&audio[..bytes as usize]);
                    expected.push(0);
                    assert_eq!(m.output, expected);
                    assert_eq!(m.audio, original.audio);
                    assert_eq!(m.slots, original.slots);
                    assert_eq!(m.ops.last(), Some(&Inspect(b.format, frames)));
                    if !damaged && !short && ack == Ack::Unknown {
                        assert_eq!(report.certified, continuity == Continuity::Established);
                        assert_eq!(report.salvage, None);
                        continue;
                    }
                    let loss = unverified(report, h, continuity);
                    assert_eq!((loss.claimed_frames, loss.short_frames), (5, 5 - frames));
                    assert_eq!(loss.pending_ahead, 0);
                    assert_eq!(
                        loss.acknowledged_loss,
                        match ack {
                            Ack::Unknown => None,
                            Ack::Exact(n) => Some(AcknowledgedLoss::Exact(n - frames)),
                            Ack::AtLeast(n) => Some(AcknowledgedLoss::AtLeast(n - frames)),
                        }
                    );
                    if damaged {
                        assert_eq!(loss.damaged, Some(loss.issue));
                        assert_eq!((loss.issue.slot, loss.issue.offset, loss.issue.fault), (Some(0), Some(105), Fault::Crc));
                    } else {
                        assert_eq!(loss.damaged, None);
                        assert_eq!(loss.issue.fault, if short { Fault::End } else { Fault::Acknowledgment });
                    }
                }
            }
        }
    }
}

#[test]
fn short_audio_requires_an_intact_header_and_valid_support() {
    let b = binding(Pcm24);
    let mut m = source(b, &[], 3);
    let report = m.run(b, UNKNOWN).unwrap();
    assert_eq!(unverified(report, UNKNOWN, Continuity::Established).short_frames, 3);
    assert_eq!(m.output, header(b.format, 0));
    m.audio.pop();
    assert!(m.run(b, UNKNOWN).is_err());
    let mut m = source(b, &[1, 2, 3], 3);
    m.slot(0)[92] ^= 1;
    let original = m.clone();
    for field in [8, 80, 92, 96] {
        let mut bad = original.clone();
        bad.slot(1)[field] ^= 1;
        if field < 92 {
            seal(bad.slot(1));
        }
        assert_eq!(issue(&mut bad, b, UNKNOWN).fault, Fault::Crc);
        assert!(!bad.ops.iter().any(|op| matches!(op, Write(..) | Resize(_))));
    }
    m.slot(1)[96] = 0;
    assert_eq!(issue(&mut m, b, UNKNOWN).fault, Fault::Crc);
    let mut conflict = source(b, &[1, 2, 3], 3);
    conflict.slot(0).copy_from_slice(&wire(b, 1, 2));
    assert_eq!(issue(&mut conflict, b, UNKNOWN).fault, Fault::End);
    let mut m = original;
    m.capacity = 107;
    assert_eq!(m.run(b, UNKNOWN), Err(Failure::Incomplete { stage: Stage::Copy, required: 108 }));
    m.capacity = 108;
    let report = m.run(b, UNKNOWN).unwrap();
    assert_eq!(unverified(report, UNKNOWN, Continuity::Established).short_frames, 2);
    let inspect = m.ops.iter().position(|op| matches!(op, Inspect(..))).unwrap();
    let prior = m.ops.iter().position(|op| matches!(op, Resize(_) | Write(..))).unwrap();
    assert!(prior < inspect);
    m.late = Some(Continuity::Contradicted);
    assert_eq!(m.run(b, UNKNOWN), Err(Failure::Refused(Stage::Continuity)));
}

const LARGE_COUNT: u64 = 4_294_967_297;
const LARGE_END: u64 = 80 + 2 * LARGE_COUNT;

// A repeated byte fills both scratch halves up front. Header readback
// can overwrite only their first 80 bytes, restored on each audio read.
struct Virtual {
    slots: Vec<u8>,
    header: [u8; 80],
    written: u64,
    source_read: u64,
    passes: usize,
    compared: u64,
    resized: bool,
    inspected: bool,
    largest: [usize; 3],
}

impl Virtual {
    fn span(&mut self, stream: usize, offset: u64, n: usize) -> u64 {
        assert!((1..=65536).contains(&n));
        self.largest[stream] = self.largest[stream].max(n);
        let end = offset.checked_add(n as u64).unwrap();
        assert!(end <= LARGE_END);
        end
    }
}

impl Store for Virtual {
    fn exclusive(&self) -> bool {
        true
    }
    fn continuity(&self) -> Continuity {
        Continuity::Established
    }
    fn bound(&self, _: &Binding) -> bool {
        true
    }
    fn creation(&self, _: &Binding) -> Creation {
        Creation::Complete
    }
    fn confirm_creation(&mut self, _: &Binding) -> bool {
        unreachable!()
    }
    fn reserve(&mut self, _: u128, _: u128) -> bool {
        unreachable!()
    }
    fn len(&self, object: Object) -> Option<u64> {
        Some(match object {
            Slots => self.slots.len() as u64,
            Audio => LARGE_END,
            Output if self.resized => LARGE_END,
            Output => self.written,
        })
    }
    fn read(&mut self, object: Object, offset: u64, dst: &mut [u8]) -> Option<usize> {
        let n = dst.len();
        match object {
            Slots => dst.copy_from_slice(&self.slots[offset as usize..][..n]),
            Audio => {
                if self.source_read == LARGE_END {
                    assert_eq!(self.written, LARGE_END);
                    self.source_read = 80;
                }
                if offset == 80 {
                    self.passes += 1;
                }
                assert_eq!(offset, self.source_read);
                self.source_read = self.span(0, offset, n);
                dst[..n.min(80)].fill(0x5a);
            }
            Output => {
                assert_eq!(offset, self.compared);
                self.compared = self.span(2, offset, n);
                assert!(self.compared <= self.written);
                dst[..n.min(80)].fill(0x5a);
                if offset < 80 {
                    let head = &self.header[offset as usize..self.compared.min(80) as usize];
                    dst[..head.len()].copy_from_slice(head);
                }
            }
        }
        Some(n)
    }
    fn write(&mut self, object: Object, offset: u64, src: &[u8]) -> Option<usize> {
        assert_eq!(object, Output);
        assert_eq!(offset, self.written);
        self.written = self.span(1, offset, src.len());
        let prefix = 80_u64.saturating_sub(offset).min(src.len() as u64) as usize;
        if prefix > 0 {
            self.header[offset as usize..][..prefix].copy_from_slice(&src[..prefix]);
        }
        if prefix < src.len() {
            assert_eq!(src[prefix], 0x5a);
            assert_eq!(src.last(), Some(&0x5a));
        }
        Some(src.len())
    }
    fn output_capacity(&self) -> u64 {
        LARGE_END
    }
    fn set_output_len(&mut self, bytes: u64) -> bool {
        assert_eq!(bytes, LARGE_END);
        self.resized = true;
        true
    }
    fn inspected(&mut self, format: Format, frames: u64) -> bool {
        assert_eq!(format, binding(Pcm16).format);
        assert_eq!(frames, LARGE_COUNT);
        assert_eq!(self.compared, LARGE_END);
        self.inspected = true;
        true
    }
}

#[test]
fn virtual_rf64_recovery_caps_each_transfer() {
    let mut b = binding(Pcm16);
    b.limits.frames = LARGE_COUNT;
    b.limits.extent = LARGE_END;
    b.limits.samples = LARGE_COUNT;
    b.limits.bytes = LARGE_END + 1024;
    b.limits.requests = LARGE_COUNT + 1024;
    b.limits.work = LARGE_END * 4;
    let mut m = Ram::new();
    m.slot(0).copy_from_slice(&wire(b, LARGE_COUNT, LARGE_COUNT));
    m.slot(1).fill(0);
    let mut store = Virtual {
        slots: m.slots,
        header: [0; 80],
        written: 0,
        source_read: 80,
        passes: 0,
        compared: 0,
        resized: false,
        inspected: false,
        largest: [0; 3],
    };
    let mut expected = header(b.format, 0);
    let h = History { ack: Ack::Exact(LARGE_COUNT), pending: Pending::None };
    let report = recover(&mut store, b, &expected, DIGEST, h, &mut vec![0x5a; 2 * 65537]).unwrap();
    assert!(report.certified);
    assert_eq!(report.salvage, None);
    assert_eq!((report.frames, report.end, report.verified_len), (LARGE_COUNT, LARGE_END, LARGE_END));
    assert!(store.inspected && store.resized);
    assert_eq!(store.passes, 2);
    assert_eq!([store.source_read, store.written, store.compared], [LARGE_END; 3]);
    assert_eq!(store.largest, [65536; 3]);
    expected[..4].copy_from_slice(b"RF64");
    expected[4..8].fill(255);
    expected[12..16].copy_from_slice(b"ds64");
    expected[20..28].copy_from_slice(&(LARGE_END - 8).to_le_bytes());
    expected[28..36].copy_from_slice(&(LARGE_COUNT * 2).to_le_bytes());
    expected[36..44].copy_from_slice(&LARGE_COUNT.to_le_bytes());
    expected[76..80].fill(255);
    assert_eq!(store.header.as_slice(), expected);
}

fn trace(b: Binding) -> (usize, Vec<Op>) {
    let mut m = Ram::new();
    let mut r = m.start(b).unwrap();
    r.append(ONE, &mut [0; 2]).unwrap();
    r.acknowledge(1).unwrap();
    r.append(TWO, &mut [0; 4]).unwrap();
    assert_eq!(m.slot(0), wire(b, 2, 3));
    assert_eq!(m.slot(1), wire(b, 1, 1));
    let start = m.ops.iter().position(|op| op == &Register).unwrap() + 1;
    (start, m.ops)
}

#[test]
fn every_transaction_write_and_visible_marker_despite_failure() {
    let b = binding(Pcm16);
    let (start, ops) = trace(b);
    assert_eq!(
        ops[start..],
        [
            Write(Audio, 80, 2),
            Write(Slots, 256, 96),
            Write(Slots, 352, 1),
            Write(Slots, 109, 1),
            Write(Audio, 82, 4),
            Write(Slots, 13, 96),
            Write(Slots, 109, 1),
        ]
    );
    for index in start..ops.len() {
        for fault in [Injection::Fail, Injection::Short, Injection::Over, Injection::LostReply] {
            let mut m = Ram::new();
            m.inject = Some((index, fault));
            let mut r = m.start(b).unwrap();
            let second = index >= start + 3;
            let (input, ack, p) = if second {
                r.append(ONE, &mut [0; 2]).unwrap();
                r.acknowledge(1).unwrap();
                (TWO, 1, 2)
            } else {
                (ONE, 0, 1)
            };
            assert!(matches!(r.append(input, &mut [0; 4]), Err(Failure::Write(_))));
            assert_eq!(r.accepted(), ack);
            assert!(r.append(input, &mut [0; 4]).is_err());
            assert!(r.retry_append(ack, input, &mut [0; 4]).is_err());
            assert!(r.finish().is_err());
            assert!(r.acknowledge(ack + u64::from(p)).is_err());
            assert_eq!(m.ops, ops[..=index]);
            let history = History { ack: Ack::Exact(ack), pending: Pending::Append { start: ack, frames: p } };
            let published = (index == start + 2 || index == start + 6) && matches!(fault, Injection::Over | Injection::LostReply);
            let count = if published { ack + u64::from(p) } else { ack };
            let report = m.run(b, history).unwrap();
            assert!(report.certified);
            assert_eq!(report.frames, count);
            assert_eq!(report.exposure, if published { Exposure::Whole } else { Exposure::Missing(p) });
            let mut expected = header(b.format, count as u32);
            expected.extend(&[7_u8, 0, 255, 255, 12, 0][..2 * count as usize]);
            assert_eq!(m.output, expected);
        }
    }
}

#[test]
fn finish_interruption_never_changes_the_selected_audio() {
    for (encoding, planes, payload, patches) in [
        (Pcm24, Planes::I32(&[&[-1]]), vec![255, 255, 255, 0], vec![Write(Audio, 107, 1), Write(Audio, 100, 4), Write(Audio, 0, 8)]),
        (Float32, Planes::F32(&[&[-0.0]]), vec![0, 0, 0, 128], vec![Write(Audio, 112, 4), Write(Audio, 104, 4), Write(Audio, 0, 8)]),
    ] {
        let b = binding(encoding);
        let mut full = Ram::new();
        let mut r = full.start(b).unwrap();
        r.append(planes, &mut [0; 4]).unwrap();
        r.acknowledge(1).unwrap();
        r.finish().unwrap();
        let start = full.ops.len() - patches.len();
        assert_eq!(full.ops[start..], patches);
        for index in start..full.ops.len() {
            let mut m = Ram::new();
            m.inject = Some((index, Injection::Short));
            let mut r = m.start(b).unwrap();
            r.append(planes, &mut [0; 4]).unwrap();
            r.acknowledge(1).unwrap();
            assert!(matches!(r.finish(), Err(Failure::Write(_))));
            assert!(r.finish().is_err());
            assert!(r.append(planes, &mut [0; 4]).is_err());
            assert_eq!(m.ops, full.ops[..=index]);
            assert_eq!(m.slots, full.slots);
            assert_eq!(m.run(b, UNKNOWN).unwrap().frames, 1);
            let mut expected = header(b.format, 1);
            expected.extend(&payload);
            assert_eq!(m.output, expected);
        }
    }
}

fn issue(m: &mut Ram, b: Binding, h: History) -> Issue {
    let Failure::Slot(problem) = m.run(b, h).unwrap_err() else {
        panic!("expected a slot diagnostic");
    };
    problem
}

#[test]
fn synthetic_pairs_require_more_than_newest_sequence() {
    let b = binding(Pcm16);
    let mut m = source(b, &[0; 80], 1);
    for (first, second, expected) in [
        ((2, 2), (3, 10), Ok(1)),
        ((3, 10), (2, 2), Ok(0)),
        ((2, 2), (2, 2), Ok(0)),
        ((2, 3), (2, 2), Err((Fault::Duplicate, 1, 72))),
        ((3, 11), (2, 2), Err((Fault::Increase, 0, 72))),
        ((2, 5), (3, 5), Err((Fault::Increase, 1, 72))),
        ((2, 5), (3, 4), Err((Fault::Increase, 1, 72))),
        ((4, 5), (2, 4), Err((Fault::Gap, 0, 64))),
        ((1, 1), (3, 3), Err((Fault::Gap, 1, 64))),
    ] {
        m.slot(0).copy_from_slice(&wire(b, first.0, first.1));
        m.slot(1).copy_from_slice(&wire(b, second.0, second.1));
        match expected {
            Ok(slot) => {
                let report = m.run(b, UNKNOWN).unwrap();
                assert_eq!(report.record_slot, slot);
                assert_eq!((report.sequence, report.frames), [first, second][slot]);
            }
            Err((fault, slot, field)) => {
                let bad = issue(&mut m, b, UNKNOWN);
                assert_eq!(bad.fault, fault);
                assert_eq!(bad.slot, Some(slot));
                assert_eq!(bad.offset, Some(BASE[slot] + field));
            }
        }
    }
}

#[test]
fn published_corruption_and_generation_filter() {
    let b = binding(Pcm16);
    for (at, fault) in [
        (0, Fault::Magic),
        (4, Fault::Version),
        (6, Fault::Length),
        (8, Fault::Id),
        (24, Fault::Generation),
        (32, Fault::Digest),
        (64, Fault::Pairing),
        (72, Fault::Count),
        (80, Fault::End),
        (88, Fault::Maximum),
        (92, Fault::Crc),
        (96, Fault::Marker),
    ] {
        let mut m = source(b, &[0; 4], 1);
        let slot = m.slot(1);
        slot[at] ^= if at == 64 { 1 } else { 128 };
        if at < 92 {
            seal(slot);
        }
        let bad = if matches!(fault, Fault::Magic | Fault::Version | Fault::Length | Fault::Crc) {
            let report = m.run(b, UNKNOWN).unwrap();
            let loss = unverified(report, UNKNOWN, Continuity::Established);
            assert_eq!(loss.damaged, Some(loss.issue));
            assert_eq!((report.frames, report.record_slot, report.suffix_bytes), (0, 0, 4));
            assert_eq!(m.output, header(b.format, 0));
            loss.issue
        } else {
            issue(&mut m, b, UNKNOWN)
        };
        assert_eq!(bad.fault, fault);
        assert_eq!(bad.slot, Some(1));
        assert_eq!(bad.offset, Some(BASE[1] + if at == 64 { 72 } else { at as u64 }));
    }
    let mut m = source(b, &[0; 4], 1);
    let mut stale = b;
    stale.generation -= 1;
    stale.digest.fill(99);
    stale.max = 2;
    m.slot(1).copy_from_slice(&wire(stale, 88, 1));
    assert_eq!(m.run(b, UNKNOWN).unwrap().frames, 0);
    m.slot(1)[92] ^= 1;
    let report = m.run(b, UNKNOWN).unwrap();
    assert_eq!(unverified(report, UNKNOWN, Continuity::Established).issue.fault, Fault::Crc);
    m.slot(1)[96] = 0;
    m.slot(0)[96] = 0;
    let none = issue(&mut m, b, UNKNOWN);
    assert_eq!((none.fault, none.slot, none.offset), (Fault::NoCurrent, None, None));
    m.slot(0)[96] = 0xa5;
    m.slot(0)[0] = 0;
    m.slot(1)[96] = 1;
    assert_eq!(issue(&mut m, b, UNKNOWN).fault, Fault::Magic);
}

#[test]
fn absent_bytes_are_absolute_and_checked_before_reading() {
    let b = binding(Pcm16);
    for (len, slot, at, fault) in
        [(4, 0, 13, Fault::Body), (109, 0, 109, Fault::Marker), (110, 1, 256, Fault::Body), (310, 1, 310, Fault::Body), (352, 1, 352, Fault::Marker)]
    {
        let mut m = source(b, &[0; 2], 1);
        m.slots.truncate(len);
        let bad = issue(&mut m, b, UNKNOWN);
        assert_eq!((bad.slot, bad.offset, bad.fault), (Some(slot), Some(at), fault));
        assert!(m.ops.is_empty());
    }
    let mut m = source(b, &[0; 2], 1);
    m.chunk = 7;
    assert_eq!(m.run(b, UNKNOWN).unwrap().frames, 1);
    let index = m.ops.iter().position(|op| matches!(op, Read(Slots, 20, _))).unwrap();
    m.ops.clear();
    m.inject = Some((index, Injection::Short));
    let bad = issue(&mut m, b, UNKNOWN);
    assert_eq!((bad.fault, bad.slot, bad.offset), (Fault::Body, Some(0), Some(20)));
}

#[test]
fn acknowledgment_and_pending_are_independent_evidence() {
    let b = binding(Pcm16);
    let mut m = source(b, &[0; 16], 3);
    let published = Pending::Append { start: 0, frames: 3 };
    let missing = Pending::Append { start: 3, frames: 2 };
    for ack in [Ack::Unknown, Ack::AtLeast(0), Ack::AtLeast(3)] {
        for pending in [Pending::None, Pending::Unknown, missing, published] {
            let h = History { ack, pending };
            let report = m.run(b, h).unwrap();
            assert_eq!(report.history, h);
            assert_eq!(report.exposure, Exposure::Uncertain(8));
        }
    }
    for (a, pending, expected) in [
        (0, published, Exposure::Whole),
        (3, missing, Exposure::Missing(2)),
        (3, Pending::None, Exposure::Whole),
        (3, Pending::Unknown, Exposure::Uncertain(8)),
    ] {
        let h = History { ack: Ack::Exact(a), pending };
        assert_eq!(m.run(b, h).unwrap().exposure, expected);
    }
    for (ack, pending) in [
        (Ack::Exact(0), Pending::Unknown),
        (Ack::Exact(2), Pending::None),
        (Ack::Exact(3), published),
        (Ack::Unknown, Pending::Append { start: 2, frames: 1 }),
        (Ack::Unknown, Pending::Append { start: 3, frames: 9 }),
        (Ack::Unknown, Pending::Append { start: 3, frames: 0 }),
    ] {
        assert!(m.run(b, History { ack, pending }).is_err());
    }
    let h = History { ack: Ack::AtLeast(4), pending: Pending::None };
    let report = m.run(b, h).unwrap();
    assert_eq!(unverified(report, h, Continuity::Established).issue.fault, Fault::Acknowledgment);
}

#[test]
fn continuity_must_cover_verification() {
    let b = binding(Pcm24);
    for (early, late) in [
        (Continuity::Unknown, Continuity::Established),
        (Continuity::Established, Continuity::Unknown),
        (Continuity::Established, Continuity::Contradicted),
    ] {
        let mut m = source(b, &[0; 3], 1);
        m.evidence = early;
        m.late = Some(late);
        let result = m.run(b, UNKNOWN);
        if late == Continuity::Contradicted {
            assert_eq!(result, Err(Failure::Refused(Stage::Continuity)));
        } else {
            let report = result.unwrap();
            assert!(!report.certified);
            assert_eq!(report.continuity, Continuity::Unknown);
        }
    }
}

#[test]
fn interruption_during_reconstruction_restarts_from_unchanged_originals() {
    let b = binding(Pcm24);
    let payload = [1, 2, 3, 4, 5, 6, 7, 8, 9];
    let original = source(b, &payload, 3);
    let mut good = original.clone();
    let report = good.run(b, UNKNOWN).unwrap();
    let mut expected = header(b.format, 3);
    expected.extend(payload);
    expected.push(0);
    assert_eq!(good.output, expected);
    assert_eq!(
        good.ops
            .iter()
            .filter_map(|op| match op {
                Read(Slots, _, count) => Some(count),
                _ => None,
            })
            .sum::<usize>(),
        194
    );
    let mut checked = [false; 114];
    for (i, &op) in good.ops.iter().enumerate() {
        if let Read(Output, offset, len) = op {
            checked[offset as usize..offset as usize + len].fill(true);
            let mut liar = original.clone();
            liar.inject = Some((i, Injection::Corrupt));
            assert!(matches!(liar.run(b, UNKNOWN), Err(Failure::Refused(_))));
        }
        for fault in [Injection::Fail, Injection::Short, Injection::Over] {
            let mut m = original.clone();
            m.inject = Some((i, fault));
            let err = m.run(b, UNKNOWN).unwrap_err();
            match op {
                Read(Audio, ..) | Inspect(..) => assert!(matches!(err, Failure::Refused(_))),
                Read(Slots, ..) => assert!(matches!(err, Failure::Slot(_))),
                Write(Output, ..) | Read(Output, ..) | Resize(_) => {
                    assert!(matches!(err, Failure::Incomplete { .. }));
                }
                _ => panic!("unexpected reconstruction operation {op:?}"),
            }
            assert_eq!(m.audio, original.audio);
            assert_eq!(m.slots, original.slots);
            m.inject = None;
            assert_eq!(m.run(b, UNKNOWN).unwrap(), report);
            assert_eq!(m.output, expected);
            assert_eq!(m.run(b, UNKNOWN).unwrap(), report);
            assert_eq!(m.output, expected);
        }
    }
    assert!(checked.into_iter().all(|seen| seen));
    let mut m = original;
    m.capacity = 113;
    assert_eq!(m.run(b, UNKNOWN), Err(Failure::Incomplete { stage: Stage::Copy, required: 114 }));
    m.capacity = 114;
    let h = header(b.format, 0);
    assert_eq!(recover(&mut Adapter(&mut m), b, &h, DIGEST, UNKNOWN, &mut [0]), Err(Failure::Incomplete { stage: Stage::Scratch, required: 2 }));
    assert!(!m.ops.iter().any(|op| matches!(op, Write(..) | Resize(_))));
    assert_eq!(recover(&mut Adapter(&mut m), b, &h, DIGEST, UNKNOWN, &mut [0; 2]).unwrap(), report);
    assert_eq!(m.output, expected);
}
