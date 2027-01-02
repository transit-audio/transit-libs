use transit_audio_file_flac::*;

const B: usize = 4096;
const MASK: &str = "WAVEFORMATEXTENSIBLE_CHANNEL_MASK";
const VENDOR: &str = "transit-audio-file-flac";

fn mono() -> Format {
    Format { rate: 44100, channels: 1, bits: 16, effort: Effort::Fast, mask: None }
}
fn unlimited() -> WriteLimits {
    WriteLimits { samples: u64::MAX, extent: u64::MAX, requests: u64::MAX, bytes: u64::MAX, work: u64::MAX, metadata: u64::MAX }
}
struct Storage {
    pending: Vec<i32>,
    encoded: Vec<u8>,
    scratch: Vec<i64>,
    points: Vec<Point>,
}
impl Storage {
    fn new(f: Format, p: usize) -> Self {
        let r = requirements(f).unwrap();
        assert_eq!(r.pending, B * f.channels as usize);
        Self { pending: vec![0; r.pending], encoded: vec![0; r.encoded], scratch: vec![0; r.scratch], points: vec![Point::default(); p] }
    }
    fn space(&mut self) -> WriteSpace<'_> {
        WriteSpace { pending: &mut self.pending, encoded: &mut self.encoded, scratch: &mut self.scratch, points: &mut self.points }
    }
}
fn rule<T>(r: Result<T, Fault>, expected: &str) {
    match r {
        Ok(_) => panic!("expected {expected}"),
        Err(e) => assert_eq!(e.rule, expected, "{e:?}"),
    }
}
#[derive(Default)]
struct Sink {
    data: Vec<u8>,
    writes: Vec<(usize, usize)>,
    total: u64,
}
impl Sink {
    fn accept(&mut self, offset: u64, bytes: &[u8]) {
        assert!(!bytes.is_empty());
        let a = usize::try_from(offset).unwrap();
        let end = a + bytes.len();
        assert!(a == self.data.len() || (a >= 12 && end <= self.data.len()));
        self.data.resize(end.max(self.data.len()), 0);
        self.data[a..end].copy_from_slice(bytes);
        self.writes.push((a, end));
        self.total += bytes.len() as u64;
    }
    fn check(&self, c: WriteCost) {
        assert_eq!(c.requests, self.writes.len() as u64);
        assert_eq!(c.bytes, self.total);
    }
}
macro_rules! drain {
    ($sink:expr,$op:expr) => {{
        match $op {
            Err(e) => panic!("{e:?}"),
            Ok(mut op) => {
                let mut reply = None;
                loop {
                    let before = op.cost();
                    match op.step(reply).unwrap() {
                        WriteStep::Write { offset, bytes } => {
                            $sink.accept(offset, bytes);
                            let c = op.cost();
                            $sink.check(c);
                            assert!(c.work >= before.work);
                            reply = Some(true);
                        }
                        WriteStep::Done(result) => {
                            $sink.check(op.cost());
                            assert!(op.step(None).is_err());
                            break result;
                        }
                    }
                }
            }
        }
    }};
}
fn be(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |x, &v| x << 8 | v as u64)
}
fn comments(vendor: &str, fields: &[&str]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend((vendor.len() as u32).to_le_bytes());
    bytes.extend(vendor.as_bytes());
    bytes.extend((fields.len() as u32).to_le_bytes());
    for s in fields {
        bytes.extend((s.len() as u32).to_le_bytes());
        bytes.extend(s.as_bytes());
    }
    bytes
}
fn metadata(p: usize, comment: &[u8]) -> usize {
    let n = 50 + p * 18 + comment.len();
    assert!(n > 50);
    n
}
fn packed(f: Format) -> u64 {
    (u64::from(f.rate) << 44) | (u64::from(f.channels - 1) << 41) | (u64::from(f.bits - 1) << 36)
}
fn opening(data: &[u8], f: Format, p: usize, comment: &[u8]) {
    assert_eq!(data.len(), metadata(p, comment));
    assert_eq!(&data[..12], b"fLaC\x00\x00\x00\x22\x10\x00\x10\x00");
    assert_eq!(&data[12..18], &[0; 6]);
    assert_eq!(be(&data[18..26]), packed(f));
    assert_eq!(&data[26..42], &[0; 16]);
    assert_eq!(data[42], 3);
    assert_eq!(be(&data[43..46]), (18 * p) as u64);
    let a = 46 + 18 * p;
    for entry in data[46..a].as_chunks::<18>().0 {
        assert_eq!(be(&entry[..8]), u64::MAX);
    }
    assert_eq!(data[a], 0x84);
    assert_eq!(be(&data[a + 1..a + 4]), comment.len() as u64);
    assert_eq!(&data[a + 4..], comment);
}
fn rate_code(rate: u32) -> u8 {
    match rate {
        88200 => 1,
        176400 => 2,
        192000 => 3,
        8000 => 4,
        16000 => 5,
        22050 => 6,
        24000 => 7,
        32000 => 8,
        44100 => 9,
        48000 => 10,
        96000 => 11,
        r if r.is_multiple_of(1000) && r <= 255000 => 12,
        ..=65535 => 13,
        r if r.is_multiple_of(10) && r <= 655350 => 14,
        _ => 0,
    }
}
fn header(frame: &[u8], f: Format, b: usize, ordinal: usize) -> usize {
    let bc = match b {
        192 => 1,
        576 => 2,
        1152 => 3,
        2304 => 4,
        256 => 8,
        512 => 9,
        1024 => 10,
        2048 => 11,
        4096 => 12,
        ..=255 => 6,
        _ => 7,
    };
    let rc = rate_code(f.rate);
    assert_eq!(&frame[..3], &[255, 248, bc * 16 + rc]);
    assert_eq!(
        frame[3] & 15,
        match f.bits {
            16 => 8,
            20 => 10,
            24 => 12,
            32 => 14,
            _ => unreachable!(),
        }
    );
    if f.channels != 2 || f.effort == Effort::Fast {
        assert_eq!(frame[3] >> 4, f.channels - 1);
    }
    let mut i = if ordinal < 128 {
        assert_eq!(frame[4] as usize, ordinal);
        5
    } else {
        assert!(ordinal < 2048);
        assert_eq!(&frame[4..6], &[0xc0 | (ordinal >> 6) as u8, 0x80 | (ordinal & 63) as u8]);
        6
    };
    if bc == 6 || bc == 7 {
        let len = (bc - 5) as usize;
        assert_eq!(be(&frame[i..i + len]), b as u64 - 1);
        i += len;
    }
    if rc >= 12 {
        let len = if rc == 12 { 1 } else { 2 };
        let multiplier = match rc {
            12 => 1000,
            13 => 1,
            _ => 10,
        };
        assert_eq!(be(&frame[i..i + len]) * multiplier, f.rate as u64);
        i += len;
    }
    i + 1
}
fn encode(f: Format, p: usize, planes: &[&[i32]], chunk: usize) -> (Sink, Summary, usize) {
    let mut mem = Storage::new(f, p);
    let mut w = Writer::new(f, unlimited(), mem.space()).unwrap();
    let mut sink = Sink::default();
    drain!(sink, w.open(None, &[]));
    let m = format!("{MASK}=0x{:x}", f.mask.unwrap_or_default());
    let comment = if f.mask.is_some() { comments(VENDOR, &[&m]) } else { comments(VENDOR, &[]) };
    opening(&sink.data, f, p, &comment);
    let start = sink.data.len();
    let n = planes[0].len();
    for a in (0..n).step_by(chunk) {
        let end = n.min(a + chunk);
        let part: Vec<_> = planes.iter().map(|x| &x[a..end]).collect();
        let i = sink.writes.len();
        let pos = sink.data.len();
        drain!(sink, w.append(&part));
        assert_eq!(w.samples(), end as u64);
        let mut cursor = pos;
        for &(off, last) in &sink.writes[i..] {
            assert_eq!(off, cursor);
            cursor = last;
        }
        assert_eq!(cursor > pos, end / B > a / B);
    }
    let mark = sink.writes.len();
    let summary = drain!(sink, w.finish());
    sink.check(w.cost());
    let data = &sink.data;
    assert_eq!(summary.end, data.len() as u64);
    assert_eq!(summary.samples, n as u64);
    assert_eq!(summary.frames, n.div_ceil(B) as u64);
    assert_eq!(summary.subset, rate_code(f.rate) != 0 && f.mask.is_none());
    assert_eq!(be(&data[18..26]), packed(f) | n as u64);
    assert_eq!(&data[26..42], &summary.digest);
    assert_eq!(&data[8..12], &[16, 0, 16, 0]);
    let mut phase = 0;
    for &(off, end) in &sink.writes[mark..] {
        let step = if off >= start {
            0
        } else if off >= 46 && end <= 46 + 18 * summary.points {
            1
        } else if off >= 12 && end <= 18 {
            2
        } else if off >= 26 && end <= 42 {
            3
        } else if off >= 18 && end <= 26 {
            4
        } else {
            panic!("unexpected patch {off}..{end}")
        };
        assert!(step >= phase);
        phase = step;
    }
    assert_eq!(phase, 4);
    rule(w.finish(), "W.State");
    rule(w.append(planes), "W.State");
    rule(w.open(None, &[]), "W.State");
    verify(&sink.data, start, f, planes, summary, p);
    (sink, summary, start)
}
fn verify(data: &[u8], start: usize, f: Format, planes: &[&[i32]], s: Summary, p: usize) {
    let limits = Limits { metadata_bytes: u64::MAX, metadata_blocks: 100, frame_bytes: 1 << 20, work: u64::MAX };
    validate_metadata(&data[..start], limits).unwrap();
    let info = prefix42(&data[..42]).unwrap();
    let mut decoder = Decoder::new(info, start as u64, data.len() as u64, limits);
    let mut scratch = vec![0i64; B * 10];
    let mut output = vec![vec![0; B]; planes.len()];
    let mut offsets = Vec::new();
    let mut lengths = Vec::new();
    for (i, a) in (0..planes[0].len()).step_by(B).enumerate() {
        let off = decoder.offset() as usize;
        let mut views: Vec<_> = output.iter_mut().map(Vec::as_mut_slice).collect();
        let got = decoder.decode(&data[off..], &mut scratch, &mut views).unwrap();
        let b = B.min(planes[0].len() - a);
        assert_eq!(got.samples, b);
        for (actual, source) in output.iter().zip(planes) {
            assert_eq!(actual[..b], source[a..a + b]);
        }
        let end = decoder.offset() as usize;
        header(&data[off..end], f, b, i);
        assert!(end - off <= 17 + planes.len() + (b * planes.len() * f.bits as usize).div_ceil(8));
        offsets.push(off - start);
        lengths.push((end - off) as u32);
    }
    assert_eq!(decoder.offset(), data.len() as u64);
    decoder.finish().unwrap();
    assert_eq!(*lengths.iter().min().unwrap(), s.min_frame);
    assert_eq!(*lengths.iter().max().unwrap(), s.max_frame);
    assert_eq!(be(&data[12..15]), s.min_frame as u64);
    assert_eq!(be(&data[15..18]), s.max_frame as u64);
    let mut stride = (f.rate as usize).div_ceil(B);
    let mut thins = 0;
    while lengths.len().div_ceil(stride) > p {
        stride *= 2;
        thins += 1;
    }
    assert_eq!((s.stride, s.thinnings, s.points), (stride as u64, thins, lengths.len().div_ceil(stride)));
    for j in 0..p {
        let entry = &data[46 + j * 18..64 + j * 18];
        if j >= s.points {
            assert_eq!(be(&entry[..8]), u64::MAX);
            continue;
        }
        let i = j * stride;
        assert_eq!(be(&entry[..8]), (i * B) as u64);
        assert_eq!(be(&entry[8..16]), offsets[i] as u64);
        assert_eq!(be(&entry[16..]), B.min(planes[0].len() - i * B) as u64);
    }
    assert_eq!(s.tail_gap, s.samples - ((s.points - 1) * stride * B) as u64);
}

#[test]
fn rates_lengths_and_channels() {
    for (i, (rate, b)) in [
        (1, 1),
        (8000, 192),
        (16000, 256),
        (22050, 257),
        (24000, 576),
        (32000, 1152),
        (44100, 2304),
        (48000, 512),
        (88200, 1024),
        (96000, 2048),
        (176400, 4096),
        (192000, 255),
        (255000, 7),
        (65535, 5),
        (655350, 18),
        (655360, 16),
        (1048575, 19),
    ]
    .into_iter()
    .enumerate()
    {
        let channels = i % 8 + 1;
        let bits = [16, 20, 24, 32][i % 4];
        let f = Format { rate, bits, channels: channels as u8, ..mono() };
        let data: Vec<Vec<i32>> = (0..channels)
            .map(|c| {
                (0..b)
                    .map(|x| {
                        let max = i32::MAX >> (32 - bits);
                        match x % 4 {
                            0 => max,
                            1 => !max,
                            _ => (x + c) as i32,
                        }
                    })
                    .collect()
            })
            .collect();
        let refs: Vec<_> = data.iter().map(Vec::as_slice).collect();
        encode(f, 2, &refs, b);
    }
}
#[test]
fn thinning_and_chunk_independence() {
    let audio: Vec<_> = (0..12 * B + 17).map(|x| if x < B { 0 } else { (x as i16) as i32 }).collect();
    for (rate, p) in [(1, 1), (4096, 3), (4097, 3), (8000, 5), (48000, 3)] {
        let f = Format { rate, ..mono() };
        let (one, s, _) = encode(f, p, &[&audio], audio.len());
        let (many, _, _) = encode(f, p, &[&audio], 973);
        assert_eq!(one.data, many.data);
        assert_ne!(s.min_frame, s.max_frame);
    }
}
#[test]
fn comments_and_roles() {
    assert_eq!(DEFAULT_POINTS, 4096);
    let mut sink = Sink::default();
    let f = Format { channels: 3, mask: Some(0x20008), ..mono() };
    let mut mem = Storage::new(f, DEFAULT_POINTS);
    let mut w = Writer::new(f, unlimited(), mem.space()).unwrap();
    let fields = ["A=abc=123", "A=é", " ~=", "WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x20008"];
    let payload = comments("λ", &fields);
    drain!(sink, w.open(Some("λ"), &[("A", "abc=123"), ("A", "é"), (" ~", "")]));
    opening(&sink.data, f, DEFAULT_POINTS, &payload);
    assert!(sink.writes.len() > 1);
    let tags = Tags::new(&payload).unwrap();
    assert_eq!(tags.vendor(), "λ");
    assert_eq!(channel_mask(tags, 3).unwrap(), f.mask);
    assert_eq!(tags.count(), 4);
    for mask in [Some(0), None, Some(1)] {
        encode(Format { mask, ..mono() }, 1, &[&[0]], 1);
    }
    let first = "waveformatextensible_channel_mask=0X0000000000000000000a";
    for (fields, expect) in [
        (vec!["x=0x0"], None),
        (vec!["waveformatextensible_channel_mask=0x0"], Some(0)),
        (vec![first, "WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0xa"], Some(10)),
    ] {
        let payload = comments("", &fields);
        assert_eq!(channel_mask(Tags::new(&payload).unwrap(), 2).unwrap(), expect);
    }
    for value in ["0x", "0x-1", "0x1 ", " 0x1", "+0x1", "1", "0xx", "0x40000", "0x100000000", "0x7"] {
        let payload = comments("", &["a=b", &format!("{MASK}={value}")]);
        let tags = Tags::new(&payload).unwrap();
        let e = channel_mask(tags, 2).unwrap_err();
        assert_eq!(e.rule, "U.Mask");
        assert_eq!(e.byte, 19);
        assert_eq!(tags.count(), 2);
    }
    let payload = comments("", &[first, "WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0xb"]);
    rule(channel_mask(Tags::new(&payload).unwrap(), 3), "U.Mask");
}
#[test]
fn no_side_effects_on_bad_setup() {
    let f = mono();
    for bad in
        [Format { bits: 12, ..f }, Format { channels: 0, ..f }, Format { channels: 9, ..f }, Format { rate: 0, ..f }, Format { rate: 1048576, ..f }]
    {
        rule(requirements(bad), "W.Range");
    }
    for mask in [3, 1 << 18] {
        let mut mem = Storage::new(f, 1);
        rule(Writer::new(Format { mask: Some(mask), ..f }, unlimited(), mem.space()), "U.Mask");
    }
    for i in 0..3 {
        let mut mem = Storage::new(f, 1);
        match i {
            0 => {
                mem.pending.pop();
            }
            1 => {
                mem.encoded.pop();
            }
            _ => {
                mem.scratch.pop();
            }
        }
        rule(Writer::new(f, unlimited(), mem.space()), "B.Storage");
    }
    let mut mem = Storage::new(f, 1);
    let mut w = Writer::new(f, unlimited(), mem.space()).unwrap();
    rule(w.append(&[&[]]), "W.State");
    rule(w.finish(), "W.State");
    for name in ["a=b", "\x1f", "\x7f", "ä", "wAVeFORMATExtensible_channel_Mask"] {
        let before = w.cost();
        let expected = if name.eq_ignore_ascii_case(MASK) { "U.Mask" } else { "W.Range" };
        rule(w.open(None, &[(name, "1")]), expected);
        assert_eq!(w.cost().requests, 0);
        assert!(w.cost().work > before.work);
    }
    let mut sink = Sink::default();
    abandon(w.open(None, &[]).unwrap());
    drain!(sink, w.open(None, &[]));
    rule(w.open(None, &[]), "W.State");
    drain!(sink, w.append(&[&[]]));
    rule(w.finish(), "W.Empty");
    opening(&sink.data, f, 1, &comments(VENDOR, &[]));
}
#[test]
fn rejected_block_preserves_pending_and_close() {
    let f = Format { channels: 2, bits: 20, ..mono() };
    let mut mem = Storage::new(f, 1);
    let mut sink = Sink::default();
    let mut w = Writer::new(f, WriteLimits { samples: 9000, ..unlimited() }, mem.space()).unwrap();
    drain!(sink, w.open(None, &[]));
    let x = vec![-524288; B - 1];
    let y = vec![524287; B - 1];
    abandon(w.append(&[&x, &y]).unwrap());
    assert_eq!(w.samples(), 0);
    drain!(sink, w.retry_append(0, &[&x, &y]));
    rule(w.append(&[&x]), "W.Range");
    rule(w.retry_append(B as u64 - 1, &[&x, &[]]), "W.Range");
    rule(w.retry_append(B as u64 - 1, &[&[0; 5000], &[0; 5000]]), "W.Fit");
    let mut bad = vec![0; B];
    for value in [524288, -524289] {
        bad[B - 1] = value;
        let before = w.cost();
        rule(w.retry_append(B as u64 - 1, &[&bad, &bad]), "W.Range");
        assert!(w.cost().work > before.work);
        sink.check(w.cost());
        assert_eq!(w.samples(), B as u64 - 1);
    }
    abandon(w.finish_prefix().unwrap());
    let s = drain!(sink, w.finish_prefix()).summary;
    assert_eq!(s.frames, 1);
    assert_eq!(sink.data, encode(f, 1, &[&x, &y], B).0.data);
}
#[test]
fn refusal_keeps_close_reserves() {
    let f = mono();
    let n = metadata(1, &comments(VENDOR, &[])) as u64;
    let tail = [2, -1, 3];
    let (baseline, _, _) = encode(f, 1, &[&tail], 3);
    for i in 0..4 {
        let mut lim = unlimited();
        match i {
            0 => lim.extent = n + 17 + 1 + 6,
            1 => lim.bytes = n + 256,
            2 => lim.requests = baseline.writes.len() as u64,
            _ => lim.work = 10_000_000,
        }
        let mut mem = Storage::new(f, 1);
        let mut sink = Sink::default();
        let mut w = Writer::new(f, lim, mem.space()).unwrap();
        drain!(sink, w.open(None, &[]));
        drain!(sink, w.append(&[&tail]));
        let too_large = vec![0; B * 64];
        for i in 0..4 {
            if i == 0 {
                rule(w.append(&[&too_large]), "W.Fit");
            } else {
                rule(w.retry_append(3, &[&too_large]), "W.Fit");
            }
            assert_eq!(w.samples(), 3);
            sink.check(w.cost());
        }
        drain!(sink, w.finish_prefix());
        let c = w.cost();
        assert!(c.work <= lim.work && c.bytes <= lim.bytes && c.requests <= lim.requests);
        assert_eq!(sink.data, baseline.data);
    }
}
#[test]
fn every_issued_write_can_fail() {
    let f = mono();
    let audio = vec![5; B + 2];
    let (full, _, _) = encode(f, 2, &[&audio], audio.len());
    for target in 0..full.writes.len() {
        let mut mem = Storage::new(f, 2);
        let mut w = Writer::new(f, unlimited(), mem.space()).unwrap();
        let mut sink = Sink::default();
        macro_rules! fail_at {
            ($op:expr) => {{
                match $op {
                    Err(e) => panic!("{e:?}"),
                    Ok(mut op) => {
                        let mut reply = None;
                        loop {
                            match op.step(reply).unwrap() {
                                WriteStep::Write { offset, bytes } => {
                                    let index = sink.writes.len();
                                    assert_eq!(full.writes[index], (offset as usize, offset as usize + bytes.len()));
                                    if index == target {
                                        let torn = &bytes[..bytes.len() / 2];
                                        if !torn.is_empty() {
                                            sink.accept(offset, torn);
                                        }
                                        let c = op.cost();
                                        assert_eq!(c.requests, target as u64 + 1);
                                        assert_eq!(c.bytes, full.writes[..=target].iter().map(|&(a, b)| (b - a) as u64).sum::<u64>());
                                        rule(op.step(Some(false)), "I.Write");
                                        break true;
                                    }
                                    sink.accept(offset, bytes);
                                    reply = Some(true);
                                }
                                WriteStep::Done(_) => break false,
                            }
                        }
                    }
                }
            }};
        }
        assert!(fail_at!(w.open(None, &[])) || fail_at!(w.append(&[&audio])) || fail_at!(w.finish()));
        assert!(w.poisoned());
        rule(w.finish(), "I.Write");
        rule(w.append(&[&[1]]), "I.Write");
    }
}

#[test]
fn abandoned_writes() {
    for mode in 0..3 {
        let mut mem = Storage::new(mono(), 1);
        let mut w = Writer::new(mono(), unlimited(), mem.space()).unwrap();
        let mut sink = Sink::default();
        drain!(sink, w.open(None, &[]));
        let samples = vec![3; B];
        let planes = [samples.as_slice()];
        let mut op = w.append(&planes).unwrap();
        assert!(matches!(op.step(None), Ok(WriteStep::Write { .. })));
        match mode {
            0 => abandon(op),
            1 => forget_operation(op),
            _ => {
                rule(op.step(None), "I.Write");
                abandon(op);
            }
        }
        assert!(w.poisoned());
        rule(w.finish(), "I.Write");
    }
}

// Brute force on short inputs. Sort candidate tuples directly. Cost includes
// each parameter and its unary stop bits. Recompute every partition afresh.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Choice {
    bits: u64,
    kind: u8,
    method: u8,
    partition: u8,
    params: Vec<u8>,
}
fn price(x: &[i64], width: u8, effort: Effort) -> Choice {
    let depth = width as u64;
    let n = x.len();
    let mut best = Choice { bits: 8 + depth * n as u64, kind: 1, method: 0, partition: 0, params: vec![] };
    if x.iter().all(|v| *v == x[0]) {
        best = Choice { bits: 8 + depth, kind: 0, ..best };
    }
    let mut delta = x.to_vec();
    let balanced = effort == Effort::Balanced;
    for order in 0..=if balanced { 4 } else { 2 } {
        if delta.is_empty() {
            break;
        }
        if delta.iter().all(|v| v.abs() <= i32::MAX as i64) {
            let folded: Vec<_> = delta.iter().map(|v| if *v < 0 { (-2 * v - 1) as u64 } else { (2 * v) as u64 }).collect();
            for partition in 0..=if balanced { 8 } else { 0 } {
                let count = 1usize << partition;
                let size = n / count;
                if size <= order || !n.is_multiple_of(count) {
                    break;
                }
                for method in 0..=1 {
                    let mut bits = 14 + order as u64 * depth;
                    let mut params = Vec::new();
                    for j in 0..count {
                        let values = &folded[(j * size).saturating_sub(order)..(j + 1) * size - order];
                        let (cost, k) = (0..=if method == 0 { 14 } else { 30 })
                            .map(|k: u8| {
                                let cost = values.iter().map(|v| (v >> k) + 1 + k as u64).sum::<u64>();
                                (cost, k)
                            })
                            .min()
                            .unwrap();
                        bits += cost + 4 + method as u64;
                        params.push(k);
                    }
                    best = best.min(Choice { bits, kind: 8 + order as u8, method, partition, params });
                }
            }
        }
        delta = delta.windows(2).map(|p| p[1] - p[0]).collect();
    }
    best
}
fn read(bytes: &[u8], at: &mut usize, n: usize) -> u8 {
    let mut result = 0;
    for _ in 0..n {
        result = result * 2 + ((bytes[*at / 8] >> (7 - *at % 8)) & 1);
        *at += 1;
    }
    result
}
fn oracle(f: Format, planes: &[&[i32]]) -> (u8, Vec<Choice>) {
    let n = planes[0].len();
    let (sink, _, start) = encode(f, 1, planes, n);
    let frame = &sink.data[start..];
    let mut at = 8 * header(frame, f, n, 0);
    let mut options = vec![];
    let mut add = |assignment: u8, signals: Vec<(Vec<i64>, u8)>| {
        let choices: Vec<_> = signals.iter().map(|(x, width)| price(x, *width, f.effort)).collect();
        let bits = choices.iter().map(|c| c.bits).sum::<u64>();
        options.push((bits.div_ceil(8), assignment, choices));
    };
    let depth = f.bits;
    let independent: Vec<_> = planes.iter().map(|p| (p.iter().copied().map(i64::from).collect::<Vec<_>>(), depth)).collect();
    if f.channels == 2 && f.effort == Effort::Balanced {
        let left = &independent[0];
        let right = &independent[1];
        let pairs = left.0.iter().zip(&right.0);
        let side = (pairs.clone().map(|(l, r)| l - r).collect::<Vec<_>>(), depth + 1);
        let mid = (pairs.map(|(l, r)| (l + r) >> 1).collect(), depth);
        add(8, vec![left.clone(), side.clone()]);
        add(9, vec![side.clone(), right.clone()]);
        add(10, vec![mid, side]);
    }
    add(f.channels - 1, independent);
    let (bytes, code, choices) = options.into_iter().min().unwrap();
    assert_eq!(frame.len(), at / 8 + bytes as usize + 2);
    assert_eq!(frame[3] >> 4, code);
    for (index, c) in choices.iter().enumerate() {
        let first = at;
        assert_eq!(read(frame, &mut at, 8), c.kind << 1, "{c:?}");
        if c.kind >= 8 {
            let side = matches!((code, index), (8 | 10, 1) | (9, 0));
            at += (depth as usize + usize::from(side)) * (c.kind - 8) as usize;
            assert_eq!(read(frame, &mut at, 2), c.method);
            assert_eq!(read(frame, &mut at, 4), c.partition);
            for (j, k) in c.params.iter().enumerate() {
                assert_eq!(read(frame, &mut at, 4 + c.method as usize), *k);
                let count = (n >> c.partition) - if j == 0 { (c.kind - 8) as usize } else { 0 };
                for _ in 0..count {
                    while read(frame, &mut at, 1) == 0 {}
                    at += *k as usize;
                }
            }
            assert_eq!(at, first + c.bits as usize);
        } else {
            at = first + c.bits as usize;
        }
    }
    while !at.is_multiple_of(8) {
        assert_eq!(read(frame, &mut at, 1), 0);
    }
    (code, choices)
}
#[test]
fn method_parameter_and_type_ties() {
    for effort in [Effort::Fast, Effort::Balanced] {
        let f = Format { bits: 24, effort, ..mono() };
        // Constant and verbatim cost 8 + 24 bits each. Fixed zero folds
        // 2048 to 4096, costing 18 + 11 + 1 + 2 = 32 at k=11.
        let (_, c) = oracle(f, &[&[2048]]);
        assert_eq!(c[0].bits, 32);
        assert_eq!(c[0].kind, 0);
        // Every folded sample costs equally at k=0 and k=1.
        let x: Vec<_> = (0..31).map(|i| if i % 2 == 0 { -1 } else { 1 }).collect();
        let (_, c) = oracle(f, &[&x]);
        assert_eq!((c[0].kind, c[0].params.as_slice()), (8, &[0u8][..]));
        // One extra saved quotient bit pays exactly for the wider parameter.
        for extra in 0..=2 {
            let mut signal: Vec<_> = (0..31).map(|i| if i % 2 == 0 { -16384 } else { 16384 }).collect();
            for item in signal.iter_mut().skip(1).step_by(2).take(extra) {
                *item = 24576;
            }
            let (_, c) = oracle(f, &[&signal]);
            assert_eq!(c[0].kind, 8);
            assert_eq!(c[0].method, u8::from(extra == 2));
            assert_eq!(c[0].params, vec![if extra == 2 { 15 } else { 14 }]);
        }
    }
}
#[test]
fn stereo_padding_predictors_partitions_and_extremes() {
    let f = Format { effort: Effort::Balanced, bits: 32, ..mono() };
    let pair = Format { channels: 2, ..f };
    // Fixed zero costs 22 bits for 2 and 19 for 0. Independent
    // needs 44 bits and decorrelation needs 41. All pad to 48.
    assert_eq!(oracle(pair, &[&[2], &[2]]).0, 1);
    // With 1, decorrelation fits 40 bits while independent needs 42.
    assert_eq!(oracle(pair, &[&[1], &[1]]).0, 8);
    let extreme = [i32::MAX, i32::MIN, i32::MAX, 0, i32::MIN];
    assert_eq!(oracle(f, &[&extreme]).1[0].kind, 1);
    oracle(pair, &[&extreme, &[i32::MIN, i32::MAX, 0, -1, 1]]);
    let x: Vec<_> = (0..127).map(|i| i * i * i).collect();
    assert_eq!(oracle(f, &[&x]).1[0].kind, 12);
    assert_eq!(oracle(pair, &[&x, &x]).0, 8);
    let anti: Vec<_> = x.iter().map(|v| -v).collect();
    oracle(pair, &[&x, &anti]);
    let mixed: Vec<_> = (0..256)
        .map(|i| match (i / 16 % 2, i % 2) {
            (0, _) => 0,
            (_, 0) => 1 << 25,
            _ => -(1 << 25),
        })
        .collect();
    assert!(oracle(f, &[&mixed]).1[0].partition > 0);
    for n in 2..=34 {
        let l: Vec<_> = (0..n).map(|i| (i * i * 19 + n) % 23 - 11).collect();
        let r: Vec<_> = l.iter().enumerate().map(|(i, v)| v + (i % 3) as i32 - 1).collect();
        oracle(Format { bits: 20, ..pair }, &[&l, &r]);
    }
}

fn abandon<T>(_operation: T) {}
fn forget_operation<T>(operation: T) {
    std::mem::forget(operation)
}

#[test]
fn metadata_limit_counts_marker_and_utf8() {
    let payload = comments("α", &["TAG=Δ"]);
    let n = metadata(3, &payload);
    for ceiling in [n - 1, n] {
        let mut mem = Storage::new(mono(), 3);
        let mut w = Writer::new(mono(), WriteLimits { metadata: ceiling as u64, ..unlimited() }, mem.space()).unwrap();
        let mut sink = Sink::default();
        if ceiling == n {
            drain!(sink, w.open(Some("α"), &[("TAG", "Δ")]));
            opening(&sink.data, mono(), 3, &payload);
        } else {
            rule(w.open(Some("α"), &[("TAG", "Δ")]), "W.Fit");
            assert_eq!(w.cost().requests, 0);
        }
    }
}

#[test]
#[ignore = "allocates maximum seek table and corresponding sink"]
fn maximum_reservation() {
    let f = mono();
    encode(f, 932067, &[&[0]], 1);
    let mut mem = Storage::new(f, 932068);
    assert!(Writer::new(f, unlimited(), mem.space()).is_err());
}

#[test]
fn channel_mask_reads_the_whole_comment_after_iteration() {
    use transit_audio_file_flac::{Tags, channel_mask};

    let first = "waveformatextensible_channel_mask=0x1";
    let unrelated = "TITLE=été";
    let conflict = "WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x2";
    for has_conflict in [false, true] {
        let vendor = "Δ";
        let mut payload = Vec::new();
        payload.extend((vendor.len() as u32).to_le_bytes());
        payload.extend(vendor.as_bytes());
        payload.extend((2 + u32::from(has_conflict)).to_le_bytes());
        for field in [first, unrelated] {
            payload.extend((field.len() as u32).to_le_bytes());
            payload.extend(field.as_bytes());
        }
        let conflict_position = payload.len() as u64 + 4;
        if has_conflict {
            payload.extend((conflict.len() as u32).to_le_bytes());
            payload.extend(conflict.as_bytes());
        }

        let mut tags = Tags::new(&payload).unwrap();
        assert_eq!(tags.next(), Some(("waveformatextensible_channel_mask", "0x1")));
        assert_eq!(tags.next(), Some(("TITLE", "été")));
        let result = channel_mask(tags, 2);
        if has_conflict {
            let fault = result.unwrap_err();
            assert_eq!(fault.rule, "U.Mask");
            assert_eq!(fault.byte, conflict_position);
            assert_eq!(tags.next(), Some(("WAVEFORMATEXTENSIBLE_CHANNEL_MASK", "0x2")));
        } else {
            assert_eq!(result.unwrap(), Some(1));
        }
        assert_eq!(tags.next(), None);
    }
}

// Whole-file regression fingerprints after independent decoding and digest checks.
#[test]
fn cross_native_writer_signatures() {
    let expected = [
        0x4006_529e_b867_0995,
        0xbec8_a691_21d3_65be,
        0x4d47_ea13_eb49_5fef,
        0x9d42_9ac1_bbcc_e534,
        0x0524_da93_eff9_9bcb,
        0x178d_0eaf_2911_ac99,
        0xcf33_319e_3feb_a1ce,
        0x2523_bd61_46af_aa95,
    ];
    let mut actual = [0u64; 8];
    for (depth_index, bits) in [16u8, 20, 24, 32].into_iter().enumerate() {
        let mask = (1i64 << bits) - 1;
        let bias = 1i64 << (bits - 1);
        let left: Vec<i32> = (0i64..4097).map(|i| (((i * 34673) & mask) - bias) as i32).collect();
        for (effort_index, effort) in [Effort::Fast, Effort::Balanced].into_iter().enumerate() {
            let format = Format { rate: 65537, channels: 2, bits, effort, mask: None };
            let (sink, _, _) = encode(format, 3, &[&left, &left], 257);
            actual[2 * depth_index + effort_index] =
                sink.data.iter().fold(0xcbf29ce484222325u64, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3));
        }
    }
    assert_eq!(actual, expected);
}

#[test]
fn negative_odd_mid_side() {
    let f = Format { channels: 2, bits: 32, effort: Effort::Balanced, ..mono() };
    // Each pair sums to -1. Mid must round down and side needs 33 bits.
    let left: Vec<_> = (0..65).map(|i| if i % 2 == 0 { i32::MIN } else { i32::MAX }).collect();
    let right: Vec<_> = left.iter().map(|&x| !x).collect();
    let (assignment, choices) = oracle(f, &[&left, &right]);
    assert_eq!(assignment, 10);
    assert_eq!(choices[0].kind, 0);
}

#[test]
fn frame_number_expands_in_mono_and_stereo() {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for ordinal in 0..130 {
        left.extend(std::iter::repeat_n(ordinal + 1, B));
        right.extend(std::iter::repeat_n(-ordinal - 1, B));
    }
    for channels in [1, 2] {
        let f = Format { channels, rate: 4096, ..mono() };
        let planes = [left.as_slice(), right.as_slice()];
        // verify checks every header, including c2 80 and c2 81.
        let (_, summary, _) = encode(f, 5, &planes[..channels as usize], 3 * B - 1);
        assert_eq!(summary.frames, 130);
    }
}

#[test]
fn fixed_residual_limits() {
    let f = Format { bits: 32, ..mono() };
    for sign in [-1, 1] {
        for outside in [false, true] {
            // One step between two flat runs. Both first and second
            // differences hit magnitude 2^31 when the step grows by one.
            let mut x = [-sign * (1 << 30); 128];
            x[64..].fill(sign * ((1 << 30) - i32::from(!outside)));
            let (_, choices) = oracle(f, &[&x]);
            assert_eq!(choices[0].kind, if outside { 1 } else { 9 });
        }
    }
}

#[test]
fn first_partition_requires_a_residual() {
    let f = Format { bits: 32, effort: Effort::Balanced, ..mono() };
    // Second differences alternate loud and silent pairs. Two samples
    // per partition would save bits but leave only warm-ups in the first.
    let mut x = vec![900_000_000, 901_000_000];
    for i in 2..64 {
        let delta = match i % 4 {
            2 => 16384,
            3 => -16384,
            _ => 0,
        };
        x.push(2 * x[i - 1] - x[i - 2] + delta);
    }
    let (_, choices) = oracle(f, &[&x]);
    assert_eq!(choices[0].kind, 10);
    assert!(choices[0].partition < 5);
}

#[test]
fn reused_dirty_workspace() {
    let f = Format { channels: 2, effort: Effort::Balanced, ..mono() };
    let mut mem = Storage::new(f, 1);
    mem.pending.fill(i32::MIN);
    mem.encoded.fill(0xff);
    mem.scratch.fill(i64::MAX);
    mem.points.fill(Point { sample: u64::MAX, offset: u64::MAX, block: u16::MAX });
    let left: Vec<_> = (0..B + 23).map(|i| i as i32 - 100).collect();
    let right: Vec<_> = left.iter().map(|&v| !v).collect();
    for planes in [[left.as_slice(), right.as_slice()], [&right[..37], &left[..37]]] {
        let mut sink = Sink::default();
        let mut w = Writer::new(f, unlimited(), mem.space()).unwrap();
        drain!(sink, w.open(None, &[]));
        let start = sink.data.len();
        drain!(sink, w.append(&planes));
        let summary = drain!(sink, w.finish());
        verify(&sink.data, start, f, &planes, summary, 1);
        assert_eq!(sink.data, encode(f, 1, &planes, B).0.data);
    }
}

#[test]
fn rate_field_transitions() {
    for (rate, code) in [
        (999, 13),
        (1000, 12),
        (1001, 13),
        (47999, 13),
        (48000, 10),
        (48001, 13),
        (65000, 12),
        (65534, 13),
        (65535, 13),
        (65536, 0),
        (65537, 0),
        (65540, 14),
        (95990, 14),
        (96000, 11),
        (96010, 14),
        (254990, 14),
        (254999, 0),
        (255000, 12),
        (255001, 0),
        (255010, 14),
        (255999, 0),
        (256000, 14),
        (256001, 0),
        (655340, 14),
        (655349, 0),
        (655350, 14),
        (655351, 0),
        (655360, 0),
        (1048575, 0),
    ] {
        let (sink, _, start) = encode(Format { rate, ..mono() }, 1, &[&[-1, 2, 0]], 3);
        assert_eq!(sink.data[start + 2] & 15, code, "rate {rate}");
    }
}

#[test]
fn exact_append_and_close_budget() {
    // Frame 0 is already on disk, with 13 samples towards frame 1.
    // Frames 1 and 2 are completed by this append. Frame 3 is a short tail.
    let prior = B + 13;
    let n = 3 * B + 3;
    let audio = vec![27; n];
    for (channels, effort, signals, capacity, retained, thins) in [(1, Effort::Fast, 1u64, 1usize, 1u64, 2u64), (2, Effort::Balanced, 4, 3, 2, 1)] {
        let f = Format { rate: 4096, channels, bits: 20, effort, mask: None };
        let prefix = vec![&audio[..prior]; channels as usize];
        let rest = vec![&audio[prior..]; channels as usize];
        let before = {
            let mut mem = Storage::new(f, capacity);
            let mut w = Writer::new(f, unlimited(), mem.space()).unwrap();
            let mut sink = Sink::default();
            drain!(sink, w.open(None, &[]));
            drain!(sink, w.append(&prefix));
            w.cost()
        };
        let c = u64::from(channels);
        let bound = |len: u64| 17 + c + (len * c * 20).div_ceil(8);
        let frames = 2 * bound(B as u64) + bound(3);
        let requests = 3 + retained + 3;
        let bytes = frames + 18 * retained + 27;
        let work = c + 2 * c * (n - prior) as u64 + 3 * signals * 155 * B as u64 + thins * capacity as u64 + requests + bytes;
        let exact = WriteLimits {
            samples: n as u64,
            extent: before.bytes + frames,
            requests: before.requests + requests,
            bytes: before.bytes + bytes,
            work: before.work + work,
            ..unlimited()
        };
        for short in 0..=5 {
            let mut lim = exact;
            match short {
                0 => (),
                1 => lim.samples -= 1,
                2 => lim.extent -= 1,
                3 => lim.requests -= 1,
                4 => lim.bytes -= 1,
                _ => lim.work -= 1,
            }
            let mut mem = Storage::new(f, capacity);
            let mut w = Writer::new(f, lim, mem.space()).unwrap();
            let mut sink = Sink::default();
            drain!(sink, w.open(None, &[]));
            let start = sink.data.len();
            drain!(sink, w.append(&prefix));
            let expected = if short == 0 {
                drain!(sink, w.append(&rest));
                n
            } else {
                rule(w.append(&rest), "W.Fit");
                assert_eq!(
                    w.refusal(),
                    Some(match short {
                        1 => WriteLimit::Samples,
                        2 => WriteLimit::Extent,
                        3 => WriteLimit::Requests,
                        4 => WriteLimit::Bytes,
                        _ => WriteLimit::Work,
                    })
                );
                sink.check(w.cost());
                assert_eq!(w.cost().bytes, before.bytes);
                assert!(w.cost().work > before.work);
                prior
            };
            assert_eq!(w.samples(), expected as u64);
            let s = if short == 0 { drain!(sink, w.finish()) } else { drain!(sink, w.finish_prefix()).summary };
            assert_eq!(s.samples, expected as u64);
            if short == 0 {
                assert_eq!(w.cost().requests, exact.requests);
                // Count both submissions from scratch, including deferred tail work.
                let inspection = VENDOR.len() as u64 + 2 * c + n as u64 * c;
                let ingest = n as u64 * c;
                let coding = 4 * signals * 155 * B as u64;
                let compaction = thins * capacity as u64;
                let output = sink.total + sink.writes.len() as u64;
                assert_eq!(w.cost().work, inspection + ingest + coding + compaction + output);
                assert_eq!((s.points as u64, s.thinnings), (retained, thins));
            }
            assert!(s.end <= lim.extent);
            assert!(w.cost().bytes <= lim.bytes && w.cost().work <= lim.work);
            let input = vec![&audio[..expected]; channels as usize];
            verify(&sink.data, start, f, &input, s, capacity);
        }
    }
}

#[test]
fn refused_scans_leave_only_patch_work() {
    let f = mono();
    let mut mem = Storage::new(f, 1);
    let mut sink = Sink::default();
    let audio = vec![7; B];
    let lim = WriteLimits { work: 700_000, ..unlimited() };
    let mut w = Writer::new(f, lim, mem.space()).unwrap();
    drain!(sink, w.open(None, &[]));
    drain!(sink, w.append(&[&audio]));
    let patch = 18 + 27 + 4;
    let slack = lim.work - w.cost().work - patch;
    // Split the available inspection work across two rejected scans.
    for (i, budget) in [slack / 2, slack - slack / 2].into_iter().enumerate() {
        let bad = vec![32768; budget as usize - 1];
        let before = w.cost().work;
        if i == 0 {
            rule(w.append(&[&bad]), "W.Range");
        } else {
            rule(w.retry_append(B as u64, &[&bad]), "W.Range");
        }
        assert_eq!(w.cost().work, before + budget);
    }
    for _ in 0..3 {
        rule(w.retry_append(B as u64, &[&[0]]), "W.Fit");
        assert_eq!(w.cost().work, lim.work - patch);
        assert_eq!(w.samples(), B as u64);
        sink.check(w.cost());
    }
    drain!(sink, w.finish_prefix());
    assert_eq!(w.cost().work, lim.work);
    assert_eq!(sink.data, encode(f, 1, &[&audio], B).0.data);
}
#[test]
fn masked_open_reserves_one_extra_write() {
    let tags = [("A", "δ"), ("BB", "")];
    let f = Format { mask: Some(0x20000), ..mono() };
    let payload = comments("λ", &["A=δ", "BB=", &format!("{MASK}=0x20000")]);
    let bytes = metadata(2, &payload) as u64;
    // Fixed writes, slots, vendor, two tag lengths and separators,
    // two keys, one nonempty value, and the generated mask.
    let requests = 3 + 2 + 1 + 4 + 2 + 1 + 1;
    let work = bytes + requests + 2 + 2 + 1 + 2 + 2;
    let exact = WriteLimits { metadata: bytes, bytes, extent: bytes, requests, work, ..unlimited() };
    for short in
        [None, Some(WriteLimit::Metadata), Some(WriteLimit::Bytes), Some(WriteLimit::Extent), Some(WriteLimit::Requests), Some(WriteLimit::Work)]
    {
        let mut lim = exact;
        match short {
            None => (),
            Some(WriteLimit::Metadata) => lim.metadata -= 1,
            Some(WriteLimit::Extent) => lim.extent -= 1,
            Some(WriteLimit::Requests) => lim.requests -= 1,
            Some(WriteLimit::Bytes) => lim.bytes -= 1,
            Some(WriteLimit::Work) => lim.work -= 1,
            _ => unreachable!(),
        }
        let mut mem = Storage::new(f, 2);
        let mut w = Writer::new(f, lim, mem.space()).unwrap();
        let mut sink = Sink::default();
        if short.is_some() {
            rule(w.open(Some("λ"), &tags), "W.Fit");
            assert_eq!(w.refusal(), short);
            sink.check(w.cost());
        } else {
            drain!(sink, w.open(Some("λ"), &tags));
            opening(&sink.data, f, 2, &payload);
            assert_eq!(w.cost().requests, requests);
            assert_eq!(w.cost().work, work);
        }
    }
}

#[test]
fn table_and_comment_overflow_rejected_before_output() {
    let f = mono();
    for (p, expected) in [(0, "B.Storage"), (932068, "W.Range")] {
        let mut mem = Storage::new(f, p);
        rule(Writer::new(f, unlimited(), mem.space()), expected);
    }
    let mut mem = Storage::new(f, 1);
    let mut w = Writer::new(f, unlimited(), mem.space()).unwrap();
    let vendor = "v".repeat((1 << 24) - 8);
    rule(w.open(Some(&vendor), &[]), "W.Fit");
    assert_eq!(w.refusal(), Some(WriteLimit::Comment));
    assert_eq!(w.cost().requests, 0);
    assert_eq!(w.cost().bytes, 0);
}

#[test]
fn bad_shape_and_stale_refusal() {
    let payload = comments("", &["WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x0"]);
    for count in [0, 9, u8::MAX] {
        rule(channel_mask(Tags::new(&payload).unwrap(), count), "U.Mask");
    }
    let f = Format { channels: 2, ..mono() };
    let mut mem = Storage::new(f, 1);
    let mut w = Writer::new(f, WriteLimits { samples: 3, ..unlimited() }, mem.space()).unwrap();
    let mut sink = Sink::default();
    {
        let mut op = w.open(None, &[]).unwrap();
        rule(op.step(Some(true)), "W.State");
    }
    assert!(!w.poisoned());
    sink.check(w.cost());
    drain!(sink, w.open(None, &[]));
    rule(w.finish(), "W.Empty");
    rule(w.append(&[&[1; 4], &[2; 4]]), "W.Fit");
    assert_eq!(w.refusal(), Some(WriteLimit::Samples));
    rule(w.retry_append(0, &[&[0], &[0], &[0]]), "W.Range");
    assert_eq!(w.refusal(), None);
    rule(w.retry_append(0, &[&[0], &[0, 0]]), "W.Range");
    let before = w.cost().work;
    rule(w.retry_append(0, &[&[-32769, 0, 0], &[0; 3]]), "W.Range");
    assert_eq!(w.cost().work, before + 2 + 6);
    assert_eq!(w.samples(), 0);
    sink.check(w.cost());
    let valid: &[&[i32]] = &[&[-32768, 1, 2], &[32767, 0, -1]];
    drain!(sink, w.retry_append(0, valid));
    let s = drain!(sink, w.finish());
    assert_eq!(s.samples, 3);
    assert_eq!(sink.data, encode(f, 1, valid, 3).0.data);
}

// Use one reusable source block and decode from the finished stream.
// The ordinary header helper covers only one- and two-byte ordinals.
fn numbered_blocks(last: usize) -> Vec<u8> {
    let f = mono();
    let mut storage = Storage::new(f, 5);
    let mut w = Writer::new(f, unlimited(), storage.space()).unwrap();
    let mut sink = Sink::default();
    drain!(sink, w.open(None, &[]));
    let start = sink.data.len();
    let mut source = vec![0; B];
    let value = |ordinal: usize| (ordinal % 32768) as i32 - 16384;
    for ordinal in 0..=last {
        source.fill(value(ordinal));
        drain!(sink, w.append(&[&source]));
    }
    let summary = drain!(sink, w.finish());
    assert_eq!(summary.frames, (last + 1) as u64);
    assert_eq!(summary.samples, ((last + 1) * B) as u64);
    assert_eq!(summary.end, sink.data.len() as u64);
    let limits = Limits { metadata_bytes: u64::MAX, metadata_blocks: 100, frame_bytes: 1 << 20, work: u64::MAX };
    let data = sink.data;
    validate_metadata(&data[..start], limits).unwrap();
    let info = prefix42(&data[..42]).unwrap();
    let mut decoder = Decoder::new(info, start as u64, summary.end, limits);
    let mut scratch = vec![0i64; B * 10];
    let mut output = vec![0; B];
    for ordinal in 0..=last {
        let bytes = &data[decoder.offset() as usize..];
        let number: &[u8] = match ordinal {
            127 => &[0x7f],
            128 => &[0xc2, 0x80],
            2047 => &[0xdf, 0xbf],
            2048 => &[0xe0, 0xa0, 0x80],
            65535 => &[0xef, 0xbf, 0xbf],
            65536 => &[0xf0, 0x90, 0x80, 0x80],
            _ => &[],
        };
        assert!(bytes[4..].starts_with(number), "ordinal {ordinal}");
        let got = decoder.decode(bytes, &mut scratch, &mut [&mut output]).unwrap();
        assert_eq!(got.samples, B);
        source.fill(value(ordinal));
        assert_eq!(output, source, "ordinal {ordinal}");
    }
    assert_eq!(decoder.offset(), summary.end);
    decoder.finish().unwrap();
    data
}

#[test]
fn first_three_byte_ordinal() {
    numbered_blocks(2048);
}

#[test]
fn residual_limit_at_partition_edges() {
    let f = Format { bits: 32, effort: Effort::Balanced, ..mono() };
    // Index 63 closes a partition and 64 starts the next for every
    // nonzero legal partition order of this 128-sample fixed-one signal.
    for edge in [63, 64] {
        for sign in [-1, 1] {
            let mut x = [-sign * (1 << 30); 128];
            x[edge..].fill(sign * ((1 << 30) - 1));
            let (_, c) = oracle(f, &[&x]);
            assert_eq!(c[0].kind, 9);
            assert!(c[0].partition > 0);
            // One farther in the same direction invalidates every
            // positive predictor order, even in the smallest partition.
            x[edge..].fill(sign * (1 << 30));
            assert_eq!(oracle(f, &[&x]).1[0].kind, 1);
        }
    }
}

#[test]
fn first_and_last_fixed_residuals() {
    let f = Format { bits: 32, effort: Effort::Fast, ..mono() };
    // One large excursion from a flat signal puts the only nonzero
    // first difference at index 1 or n - 1. A modest DC offset makes
    // first-order prediction cheaper than coding the samples directly.
    const N: usize = 257;
    const DC: i32 = 1 << 26;
    for endpoint in [0, N - 1] {
        for sign in [-1, 1] {
            let mut x = [sign * DC; N];
            x[endpoint] = sign * (i32::MIN + DC + 1);
            assert_eq!(oracle(f, &[&x]).1[0].kind, 9);
            // One more unit makes the first and second differences
            // unrepresentable at the affected end. Order zero still fits.
            x[endpoint] -= sign;
            assert_eq!(oracle(f, &[&x]).1[0].kind, 8);
        }
    }
}
