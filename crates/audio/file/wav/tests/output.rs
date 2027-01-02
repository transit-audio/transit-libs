//! Independent plain WAVE writer contract tests.
use transit_audio_file_wav::writer::*;

const OPEN: Limits =
    Limits { frames: u64::MAX, block_frames: u64::MAX, extent: u64::MAX, samples: u64::MAX, requests: u64::MAX, bytes: u64::MAX, work: u64::MAX };
const ZERO: Cost = Cost { samples: 0, requests: 0, bytes: 0, work: 0 };
const TYPES: [Encoding; 4] = [Encoding::Pcm16, Encoding::Pcm24, Encoding::Pcm32, Encoding::Float32];

fn format(encoding: Encoding, channels: u16) -> Format {
    Format { rate: 48000, channels, mask: None, encoding }
}

fn width(e: Encoding) -> usize {
    match e {
        Encoding::Pcm16 => 2,
        Encoding::Pcm24 => 3,
        Encoding::Pcm32 | Encoding::Float32 => 4,
    }
}

fn start(f: Format) -> usize {
    match f.encoding {
        Encoding::Pcm16 if f.channels <= 2 && f.mask.is_none() => 80,
        Encoding::Float32 => 116,
        _ => 104,
    }
}

fn charged(samples: u64, requests: u64, bytes: u64) -> Cost {
    Cost { samples, requests, bytes, work: samples + requests + bytes }
}

#[derive(Clone, Copy)]
struct Event {
    at: u64,
    len: usize,
    data: [u8; 160],
}

struct Script {
    events: [Event; 8],
    count: usize,
    seen: usize,
    fault: usize,
    mode: i8,
}

impl Script {
    fn push(&mut self, at: usize, src: &[u8]) {
        let event = &mut self.events[self.count];
        event.at = at as u64;
        event.len = src.len();
        event.data[..src.len()].copy_from_slice(src);
        self.count += 1;
    }

    fn template(f: Format) -> Self {
        let mut result = Self { events: [Event { at: 0, len: 0, data: [0; 160] }; 8], count: 0, seen: 0, fault: 0, mode: 0 };
        let h = start(f);
        let stride = f.channels * width(f.encoding) as u16;
        let mut buf = [0; 116];
        buf[..4].copy_from_slice(b"RIFF");
        buf[4] = (h - 8) as u8;
        buf[8..17].copy_from_slice(b"WAVEJUNK\x1c");
        buf[48..52].copy_from_slice(b"fmt ");
        buf[52] = if h == 80 { 16 } else { 40 };
        buf[56..58].copy_from_slice(if h == 80 { &[1, 0] } else { &[254, 255] });
        buf[58] = f.channels as u8;
        buf[60..64].copy_from_slice(&f.rate.to_le_bytes());
        buf[64..68].copy_from_slice(&(f.rate * u32::from(stride)).to_le_bytes());
        buf[68] = stride as u8;
        buf[70] = 8 * width(f.encoding) as u8;
        if h != 80 {
            buf[72] = 22;
            buf[74] = buf[70];
            buf[76..80].copy_from_slice(&f.mask.unwrap_or_default().to_le_bytes());
            buf[80] = if h == 116 { 3 } else { 1 };
            buf[84..96].copy_from_slice(&[0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
        }
        if h == 116 {
            buf[96..101].copy_from_slice(b"fact\x04");
        }
        buf[h - 8..h - 4].copy_from_slice(b"data");
        result.push(0, &buf[..h]);
        result
    }

    fn close(&mut self, h: usize, frames: u32, bytes: usize) -> Size {
        let end = h + bytes;
        if bytes % 2 == 1 {
            self.push(end, &[0]);
        }
        self.push(h - 4, &(bytes as u32).to_le_bytes());
        if h == 116 {
            self.push(104, &frames.to_le_bytes());
        }
        let padded = end + bytes % 2;
        let mut outer = *b"RIFF....";
        outer[4..].copy_from_slice(&((padded - 8) as u32).to_le_bytes());
        self.push(0, &outer);
        Size { frames: frames.into(), bytes: padded as u64, rf64: false }
    }
}

impl Sink for Script {
    type Failure = u8;
    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, u8> {
        assert!(self.seen < self.count);
        let event = self.events[self.seen];
        assert_eq!(offset, event.at);
        assert_eq!(bytes, &event.data[..event.len]);
        self.seen += 1;
        if self.seen != self.fault {
            return Ok(bytes.len());
        }
        match self.mode {
            0 => Err(73),
            -1 => Ok(bytes.len() - 1),
            _ => Ok(bytes.len() + 1),
        }
    }
}

fn closed<S: Sink<Failure = u8>>(w: &mut Writer<S>) {
    let cost = w.cost();
    let accepted = w.accepted();
    assert_eq!(w.begin(), Err(Error::State));
    assert_eq!(w.fit(0), Err(Error::State));
    assert_eq!(w.append(Planes::I16(&[]), &mut []), Err(Error::State));
    assert_eq!(w.retry_append(accepted, Planes::I16(&[]), &mut []), Err(Error::State));
    assert_eq!(w.finish(), Err(Error::State));
    assert_eq!(w.finish_prefix(), Err(Error::State));
    assert_eq!(w.cost(), cost);
    assert_eq!(w.accepted(), accepted);
}

fn exercise(f: Format, n: usize, fault: usize, mode: i8, prefix: bool) {
    let c = usize::from(f.channels);
    let h = start(f);
    let stride = c * width(f.encoding);
    let mut short = [[0i16; 5]; 8];
    let mut wide = [[0i32; 5]; 8];
    let mut float = [[0f32; 5]; 8];
    let mut payload = [0; 160];
    for t in 0..n {
        for ch in 0..c {
            let k = (t + ch) % 5;
            let value = match f.encoding {
                Encoding::Pcm16 => [-32768, 32767, -1, 0, 0x4567][k],
                Encoding::Pcm24 => [-8388608, 8388607, -1, 0, 0x56789a][k],
                Encoding::Pcm32 => [i32::MIN, i32::MAX, -1, 0, 0x3456789a][k],
                Encoding::Float32 => [0x80000000u32, 0xff800000, 0x7f800000, 0x7fc12345, 0xff812345][k] as i32,
            };
            short[ch][t] = value as i16;
            wide[ch][t] = value;
            float[ch][t] = f32::from_bits(value as u32);
            for b in 0..width(f.encoding) {
                payload[t * stride + ch * width(f.encoding) + b] = (value >> (8 * b)) as u8;
            }
        }
    }
    let mut script = Script::template(f);
    script.fault = fault;
    script.mode = mode;
    if n > 0 {
        script.push(h, &payload[..2 * stride]);
        script.push(h + 2 * stride, &payload[2 * stride..n * stride]);
    }
    let size = script.close(h, n as u32, n * stride);
    if fault > script.count {
        return;
    }
    let attempts = if fault == 0 { script.count } else { fault };
    let bytes = script.events[..attempts].iter().map(|e| e.len as u64).sum();
    let last = script.events[attempts - 1];
    let declared = if prefix {
        Some(n as u64 + 1)
    } else if mode == 0 {
        None
    } else {
        Some(n as u64)
    };
    let mut w = Writer::new(script, f, declared, OPEN);
    assert_eq!(w.fit(n as u64), Ok(size));
    assert_eq!(w.cost(), ZERO);
    let mut accepted = 0;
    let mut cells = 0;
    let result = (|| {
        w.begin()?;
        if n > 0 {
            for (a, b) in [(0, 2), (2, n)] {
                let s = short.each_ref().map(|p| &p[a..b]);
                let i = wide.each_ref().map(|p| &p[a..b]);
                let x = float.each_ref().map(|p| &p[a..b]);
                let block = match f.encoding {
                    Encoding::Pcm16 => Planes::I16(&s[..c]),
                    Encoding::Float32 => Planes::F32(&x[..c]),
                    _ => Planes::I32(&i[..c]),
                };
                cells += ((b - a) * c) as u64;
                w.append(block, &mut [0xa5; 160][..(b - a) * stride])?;
                accepted = b as u64;
            }
        }
        if prefix {
            assert_eq!(w.finish(), Err(Error::Incomplete));
            w.finish_prefix().map(|p| p.size)
        } else {
            w.finish()
        }
    })();
    let expected = match (fault, mode) {
        (0, _) => Ok(size),
        (_, 0) => Err(Error::Io { offset: last.at, cause: 73 }),
        _ => Err(Error::Short { offset: last.at, actual: last.len.checked_add_signed(mode.into()).unwrap() }),
    };
    assert_eq!(result, expected);
    assert_eq!(w.accepted(), accepted);
    assert_eq!(w.cost(), charged(cells, attempts as u64, bytes));
    closed(&mut w);
    let sink = w.into_inner();
    assert_eq!(sink.seen, attempts);
    if fault == 0 {
        // Each write matched the script. Replay it into a small in-memory file.
        let mut bytes = [0; 288];
        for e in &sink.events[..attempts] {
            bytes[e.at as usize..][..e.len].copy_from_slice(&e.data[..e.len]);
        }
        inspect_header(&bytes[..h], size);
    }
}

fn inspect_header(header: &[u8], size: Size) {
    use transit_audio_file_wav::{Descriptor, Entry, Finding, Inspector, Limits as ReadLimits, Need, Revision, Status, Window};
    let revision = Revision(1);
    let mut descriptors = [Descriptor::EMPTY; 8];
    let mut entries = [Entry::EMPTY; 4];
    let mut findings = [Finding::EMPTY; 8];
    let mut reader = Inspector::new(revision, 0, Some(size.bytes), ReadLimits::UNLIMITED, &mut descriptors, &mut entries, &mut findings).unwrap();
    while let Status::Need(Need::Bytes(span)) = reader.report().status {
        let bytes = &header[span.start as usize..span.end as usize];
        reader.submit(Window { revision, at: span.start, bytes }).unwrap();
    }
    assert!(reader.report().clean(), "{:?}", reader.findings());
    assert_eq!(reader.report().declared_frames.unwrap().complete, size.frames);
}

#[test]
#[ignore = "encodes 4 GiB to a discarding sink, run in release mode"]
fn promote_at_finish() {
    struct Header([u8; 116], u64);
    impl Sink for Header {
        type Failure = ();
        fn write_at(&mut self, at: u64, bytes: &[u8]) -> Result<usize, ()> {
            if at < 116 {
                self.0[at as usize..][..bytes.len()].copy_from_slice(bytes);
            } else {
                assert_eq!(at, self.1);
                self.1 += bytes.len() as u64;
            }
            Ok(bytes.len())
        }
    }
    let f = format(Encoding::Float32, 8);
    let mut writer = Writer::new(Header([0; 116], 116), f, None, OPEN);
    writer.begin().unwrap();
    let samples = vec![0.25f32; 32768];
    let mut scratch = vec![0; samples.len() * 32];
    for _ in 0..4096 {
        writer.append(Planes::F32(&[samples.as_slice(); 8]), &mut scratch).unwrap();
    }
    let size = writer.finish().unwrap();
    let sink = writer.into_inner();
    assert!(size.rf64);
    assert_eq!(size.bytes, sink.1);
    assert_eq!(sink.0, expected_header(f, 1 << 27).0);
    inspect_header(&sink.0, size);
}

#[test]
fn byte_scripts_and_transfer_faults() {
    for e in TYPES {
        for c in 1..=8 {
            for mask in [None, Some(0), Some(1 << 17), Some((1 << c) - 1)] {
                let f = Format { mask, ..format(e, c) };
                for n in [0, 5] {
                    for prefix in [false, true] {
                        for fault in 0..=7 {
                            for mode in [-1, 0, 1] {
                                exercise(f, n, fault, mode, prefix);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// For representable layouts. Only the first returned length bytes are significant.
pub fn expected_header(f: Format, frames: u64) -> ([u8; 116], usize) {
    let h = start(f);
    let mut buf = [0; 116];
    buf[..h].copy_from_slice(&Script::template(f).events[0].data[..h]);
    let data = frames * u64::from(f.channels) * width(f.encoding) as u64;
    let outer = data + data % 2 + h as u64 - 8;
    if outer >= u64::from(u32::MAX) {
        buf[..8].copy_from_slice(b"RF64\xff\xff\xff\xff");
        buf[12..16].copy_from_slice(b"ds64");
        buf[20..28].copy_from_slice(&outer.to_le_bytes());
        buf[28..36].copy_from_slice(&data.to_le_bytes());
        buf[36..44].copy_from_slice(&frames.to_le_bytes());
        buf[h - 4..h].fill(255);
    } else {
        buf[4..8].copy_from_slice(&(outer as u32).to_le_bytes());
        buf[h - 4..h].copy_from_slice(&(data as u32).to_le_bytes());
    }
    if h == 116 {
        buf[104..108].copy_from_slice(&u32::try_from(frames).unwrap_or(u32::MAX).to_le_bytes());
    }
    (buf, h)
}

#[test]
fn sparse_fit_and_declarations() {
    for e in TYPES {
        for channels in 1..=8 {
            let f = format(e, channels);
            let h = start(f) as u64;
            let stride = width(e) as u64 * u64::from(channels);
            let marker = u64::from(u32::MAX);
            let classic_max = (marker + 7 - h) / stride;
            let maximum = (u64::MAX - 1 - h) / stride;
            for count in [classic_max - 1, classic_max, classic_max + 1, marker - 1, marker, marker + 1] {
                let data = count * stride;
                let extent = h + data + data % 2;
                let rf64 = count > classic_max;
                let size = Size { frames: count, bytes: extent, rf64 };
                let (header, len) = expected_header(f, count);
                inspect_header(&header[..len], size);
                assert_eq!(len as u64, h);
                assert_eq!(&header[..4], if rf64 { b"RF64" } else { b"RIFF" });
                let fact = u64::from(h == 116);
                let ds = u64::from(rf64);
                let cost = charged(count * u64::from(channels), 4 + fact + ds + data % 2, extent + 12 + 4 * fact + 36 * ds);
                let exact = Limits {
                    frames: count,
                    block_frames: count,
                    extent,
                    samples: cost.samples,
                    requests: cost.requests,
                    bytes: cost.bytes,
                    work: cost.work,
                };
                for (limits, expected) in [
                    (exact, Ok(size)),
                    (Limits { work: cost.work - 1, ..exact }, Err(Error::Refused(Refusal::Limit(Limit::Work)))),
                    (Limits { requests: cost.requests - 1, ..exact }, Err(Error::Refused(Refusal::Limit(Limit::Requests)))),
                    (Limits { bytes: cost.bytes - 1, ..exact }, Err(Error::Refused(Refusal::Limit(Limit::Bytes)))),
                ] {
                    let mut w = Writer::new(Script::template(f), f, Some(count), limits);
                    assert_eq!(w.fit(count), expected);
                    assert_eq!(w.begin(), Ok(()));
                    assert_eq!(w.fit(count), expected);
                    assert_eq!(w.cost(), charged(0, 1, h));
                    assert_eq!(w.into_inner().seen, 1);
                }
            }
            let mut w = Writer::new(Script::template(f), f, Some(maximum), Limits { block_frames: 1, ..OPEN });
            assert_eq!(w.begin(), Ok(()));
            assert_eq!(w.fit(maximum + 1), Err(Error::Refused(Refusal::Declared)));
            let w = Writer::new(Script::template(f), f, None, OPEN);
            assert_eq!(w.fit(maximum + 1), Err(Error::Refused(Refusal::Capacity)));
            assert_eq!(w.fit(u64::MAX), Err(Error::Refused(Refusal::Capacity)));
            assert_eq!(w.fit(maximum), Err(Error::Refused(Refusal::Limit(Limit::Bytes))));
            assert_eq!(w.fit(maximum - 100), Err(Error::Refused(Refusal::Limit(Limit::Work))));
            assert_eq!(w.into_inner().seen, 0);
        }
    }
}

#[test]
fn invalid_open_is_repeatable_and_silent() {
    let f = format(Encoding::Pcm24, 2);
    for bad in [
        Format { channels: 0, ..f },
        Format { channels: 9, ..f },
        Format { rate: 0, ..f },
        Format { rate: u32::MAX / 6 + 1, ..f },
        Format { mask: Some(7), ..f },
        Format { mask: Some(1 << 18), ..f },
    ] {
        let mut w = Writer::new(Script::template(f), bad, Some(u64::MAX), OPEN);
        assert_eq!(w.fit(0), Err(Error::Format));
        assert_eq!(w.begin(), Err(Error::Format));
        assert_eq!(w.cost(), ZERO);
        assert_eq!(w.into_inner().seen, 0);
    }
    let f = Format { rate: u32::MAX / 6, ..f };
    for (n, limits, reason) in [
        (u64::MAX, OPEN, Refusal::Capacity),
        (2, Limits { frames: 1, ..OPEN }, Refusal::Limit(Limit::Frames)),
        (2, Limits { extent: 115, ..OPEN }, Refusal::Limit(Limit::Extent)),
        (0, Limits { extent: 103, ..OPEN }, Refusal::Limit(Limit::Extent)),
        (0, Limits { requests: 2, ..OPEN }, Refusal::Limit(Limit::Requests)),
        (0, Limits { bytes: 115, ..OPEN }, Refusal::Limit(Limit::Bytes)),
        (0, Limits { work: 118, ..OPEN }, Refusal::Limit(Limit::Work)),
    ] {
        let mut w = Writer::new(Script::template(f), f, Some(n), limits);
        assert_eq!(w.fit(0), Err(Error::Refused(reason)));
        assert_eq!(w.begin(), Err(Error::Refused(reason)));
        assert_eq!(w.begin(), Err(Error::Refused(reason)));
        assert_eq!(w.cost(), ZERO);
        assert_eq!(w.into_inner().seen, 0);
    }
}

#[derive(Default)]
struct Counter {
    requests: u64,
    bytes: u64,
}
impl Sink for Counter {
    type Failure = u8;
    fn write_at(&mut self, _: u64, data: &[u8]) -> Result<usize, u8> {
        self.requests += 1;
        self.bytes += data.len() as u64;
        Ok(data.len())
    }
}

#[derive(Clone, Copy)]
enum Input {
    Good,
    Bad,
    Small,
    Empty,
    WrongEmpty,
    Count,
    Unequal,
    Wrong,
}
use Input::*;

struct Model {
    c: u16,
    frames: u64,
    declared: Option<u64>,
    limits: Limits,
    cost: Cost,
    hold: Option<Refusal>,
}

fn cap(l: Limits, frames: u64, block: u64, extent: u64, cost: Cost) -> Option<Limit> {
    [Limit::Frames, Limit::BlockFrames, Limit::Extent, Limit::Samples, Limit::Requests, Limit::Bytes, Limit::Work].into_iter().find(|which| {
        match which {
            Limit::Frames => frames > l.frames,
            Limit::BlockFrames => block > l.block_frames,
            Limit::Extent => extent > l.extent,
            Limit::Samples => cost.samples > l.samples,
            Limit::Requests => cost.requests > l.requests,
            Limit::Bytes => cost.bytes > l.bytes,
            Limit::Work => cost.work > l.work,
        }
    })
}

impl Model {
    fn end(&self, frames: u64, cost: Cost) -> (Size, Cost) {
        let b = frames * u64::from(self.c) * 3;
        (Size { frames, bytes: 104 + b + b % 2, rf64: false }, charged(cost.samples, cost.requests + 2 + b % 2, cost.bytes + 12 + b % 2))
    }

    fn plan(&self, n: u64) -> Result<(Size, Cost), Refusal> {
        let frames = self.frames + n;
        if self.declared.is_some_and(|d| frames > d) {
            return Err(Refusal::Declared);
        }
        let cells = n * u64::from(self.c);
        let cost = charged(self.cost.samples + cells, self.cost.requests + u64::from(n != 0), self.cost.bytes + 3 * cells);
        let (size, final_cost) = self.end(frames, cost);
        if let Some(limit) = cap(self.limits, frames, n, size.bytes, final_cost) {
            return Err(Refusal::Limit(limit));
        }
        Ok((size, cost))
    }

    fn attempt(&mut self, input: Input, offset: Option<u64>, n: u64) -> Result<(), Refusal> {
        if let Some(at) = offset {
            if self.hold.is_none() || self.frames != at || matches!(input, Empty | WrongEmpty) {
                return Err(Refusal::Retry);
            }
        } else if let Some(reason) = self.hold {
            return Err(reason);
        }
        match input {
            WrongEmpty | Wrong | Count | Unequal => return Err(Refusal::Shape),
            Empty => return Ok(()),
            _ => {}
        }
        let (_, cost) = self.plan(n)?;
        if matches!(input, Small) {
            return Err(Refusal::Scratch);
        }
        if matches!(input, Bad) {
            self.cost = charged(cost.samples, self.cost.requests, self.cost.bytes);
            return Err(Refusal::Range { frame: self.frames + n - 2, channel: self.c - 1 });
        }
        self.frames += n;
        self.cost = cost;
        self.hold = None;
        Ok(())
    }

    fn step(&mut self, w: &mut Writer<Counter>, input: Input, retry: i8, n: usize) {
        let c = self.c as usize;
        let offset = match retry {
            0 => None,
            1 => Some(self.frames),
            _ => Some(self.frames + 1),
        };
        let mut data = [[0i32; 6]; 8];
        data[c - 1][n - 2] = -8388609;
        data[0][n - 1] = 8388608;
        let bad = data.each_ref().map(|row| &row[..n]);
        let mut valid = [&[0i32; 6][..n]; 8];
        let block = match input {
            Bad => Planes::I32(&bad[..c]),
            Wrong => Planes::I16(&[&[0i16][..]; 8][..c]),
            Count => Planes::I32(&[]),
            Unequal if c > 1 => {
                valid[0] = &[];
                Planes::I32(&valid[..c])
            }
            Unequal => Planes::I32(&[&[], &[]]),
            Empty => Planes::I32(&[&[][..]; 8][..c]),
            WrongEmpty => Planes::F32(&[&[][..]; 8][..c]),
            Good | Small => Planes::I32(&valid[..c]),
        };
        let mut buf = [0; 144];
        let scratch = &mut buf[..3 * n * c - usize::from(matches!(input, Small))];
        let plan = self.plan(n as u64).map(|x| x.0).map_err(Error::Refused);
        assert_eq!(w.fit(n as u64), plan);
        let expected = self.attempt(input, offset, n as u64);
        if let Err(reason) = expected {
            match reason {
                Refusal::Retry | Refusal::Shape | Refusal::Scratch | Refusal::Range { .. } | Refusal::Declared | Refusal::Limit(_) => {}
                Refusal::Capacity => unreachable!(),
            }
            if !matches!(input, Empty | WrongEmpty) {
                self.hold.get_or_insert(reason);
            }
        }
        let result = match offset {
            None => w.append(block, scratch),
            Some(at) => w.retry_append(at, block, scratch),
        };
        assert_eq!(result, expected.map_err(Error::Refused));
        if let Some(held) = self.hold {
            assert_eq!(w.finish(), Err(Error::Refused(held)));
        }
        assert_eq!(w.cost(), self.cost);
        assert_eq!(w.accepted(), self.frames);
    }
}

#[test]
fn seeded_admission_model() {
    let mut seed = 0xab1c_44d2u32;
    for c in 1..=8 {
        for (limits, declared) in [
            (OPEN, None),
            (OPEN, Some(11)),
            (Limits { frames: 8, block_frames: 3, ..OPEN }, None),
            (Limits { extent: 104 + 24 * u64::from(c), ..OPEN }, None),
            (Limits { samples: 10 * u64::from(c), ..OPEN }, None),
            (Limits { requests: 6, ..OPEN }, None),
            (Limits { bytes: 116 + 24 * u64::from(c), ..OPEN }, None),
            (Limits { work: 122 + 32 * u64::from(c), ..OPEN }, None),
        ] {
            let mut m = Model { c, frames: 0, declared, limits, cost: charged(0, 1, 104), hold: None };
            let mut w = Writer::new(Counter::default(), format(Encoding::Pcm24, c), declared, limits);
            assert_eq!(w.finish(), Err(Error::State));
            assert_eq!(w.finish_prefix(), Err(Error::State));
            assert_eq!(w.append(Planes::I32(&[]), &mut []), Err(Error::State));
            assert_eq!(w.retry_append(0, Planes::I32(&[]), &mut []), Err(Error::State));
            w.begin().unwrap();
            assert_eq!(w.begin(), Err(Error::State));
            for (input, retry, n) in [
                (WrongEmpty, 0, 2),
                (Empty, 1, 2),
                (Empty, 0, 2),
                (Good, 0, 3),
                (Bad, 0, 3),
                (Good, 0, 2),
                (Empty, 1, 2),
                (Good, 2, 2),
                (Small, 1, 2),
                (Wrong, 1, 2),
                (Bad, 1, 2),
                (Good, 1, 2),
                (Good, 1, 2),
                (Good, 1, 2),
                (Good, 0, 5),
                (Good, 1, 2),
                (Count, 0, 2),
                (Unequal, 1, 2),
                (Good, 1, 2),
            ] {
                m.step(&mut w, input, retry, n);
            }
            for _ in 0..96 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let input = [Good, Good, Good, Bad, Small, Empty, WrongEmpty, Wrong, Count, Unequal][(seed as usize >> 12) % 10];
                m.step(&mut w, input, ((seed >> 24) % 3) as i8, 2 + (seed as usize % 5));
            }
            let (size, cost) = m.end(m.frames, m.cost);
            assert_eq!(w.finish_prefix(), Ok(Prefix { size }));
            assert_eq!(w.cost(), cost);
            closed(&mut w);
            let sink = w.into_inner();
            assert_eq!((sink.requests, sink.bytes), (cost.requests, cost.bytes));
        }
    }
}
