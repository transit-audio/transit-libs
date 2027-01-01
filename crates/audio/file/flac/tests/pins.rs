//! Synthetic conformance probes for the native sequential reader.
#![forbid(unsafe_code)]

use transit_audio_file_flac::{Decoder, Fault, Inspect, Inspection, Limits, Tags, prefix42, validate_metadata};

const LIMIT: Limits = Limits { metadata_bytes: 1 << 24, metadata_blocks: 64, frame_bytes: 1 << 20, work: 1 << 23 };
const GUARD: i32 = 0x5252_5252;

fn info(lo: u16, hi: u16, channels: u8, depth: u8, rate: u32, total: u64) -> Vec<u8> {
    let mut v = b"fLaC\x80\0\0\x22".to_vec();
    v.extend(lo.to_be_bytes());
    v.extend(hi.to_be_bytes());
    v.extend([0; 6]);
    let word = (u64::from(rate) << 44) | (u64::from(channels - 1) << 41) | (u64::from(depth - 1) << 36) | total;
    v.extend(word.to_be_bytes());
    v.extend([0; 16]);
    v
}

fn mono(depth: u8) -> Vec<u8> {
    info(16, 65535, 1, depth, 48000, 0)
}

fn metadata(blocks: &[(u8, &[u8])]) -> Vec<u8> {
    let mut out = mono(16);
    out[4] = 0;
    for (i, &(kind, data)) in blocks.iter().enumerate() {
        out.push(kind | if i + 1 == blocks.len() { 128 } else { 0 });
        out.extend(&(data.len() as u32).to_be_bytes()[1..]);
        out.extend(data);
    }
    out
}

fn bad<T: std::fmt::Debug>(value: Result<T, Fault>, rule: &str) -> Fault {
    let fault = value.unwrap_err();
    assert_eq!(fault.rule, rule, "{fault:?}");
    fault
}

#[test]
fn prefix_limits_and_recognition() {
    let mut p = info(16, 65535, 8, 32, 1048575, (1 << 36) - 1);
    p[26..].fill(0xe7);
    p.extend([0xcc; 10]);
    let s = prefix42(&p).unwrap();
    assert_eq!((s.channels(), s.bits(), s.rate()), (8, 32, 1048575));
    assert_eq!((s.min_block(), s.max_block()), (16, 65535));
    assert_eq!(s.total(), Some((1 << 36) - 1));
    assert_eq!(s.digest(), Some([0xe7; 16]));
    let s = prefix42(&info(16, 16, 1, 4, 1, 0)).unwrap();
    assert_eq!((s.total(), s.digest()), (None, None));
    for i in 0..42 {
        bad(prefix42(&p[..i]), "X.Truncated");
    }
    for (lo, hi) in [(0, 16), (15, 16), (17, 16)] {
        bad(prefix42(&info(lo, hi, 1, 16, 1, 0)), "M.BlockRange");
    }
    bad(prefix42(&info(16, 16, 1, 16, 0, 0)), "U.NonAudio");
    for (header, rule) in [
        (&b"OggS"[..], "N.Container"),
        (b"ID3\x04\0\0\0\0\0\x05", "N.LeadingTag"),
        (b"\xff\xf8", "N.Foreign"),
        (b"\xff\xf9", "N.Foreign"),
        (b"FLAC", "N.Magic"),
        (b"fLaC\x81", "M.First"),
        (b"fLaC\x80\0\0\x21", "M.InfoLength"),
    ] {
        let mut x = p.clone();
        x[..header.len()].copy_from_slice(header);
        bad(prefix42(&x), rule);
    }
}

#[test]
fn inspection_is_sparse_and_includes_every_header() {
    let p = metadata(&[(1, &[4; 20]), (125, &[99; 7]), (4, &[0; 8])]);
    let n = p.len() as u64;
    let exact = Limits { metadata_bytes: n - 4, metadata_blocks: 4, ..LIMIT };
    let mut i = Inspection::new(n, exact);
    let mut step = i.step(&[]).unwrap();
    for (start, width) in [(0, 42), (42, 4), (66, 4), (77, 4)] {
        assert!(matches!(step,Inspect::Read{offset,len} if offset==start as u64 && len==width));
        let bytes = &p[start..start + width];
        assert!(matches!(i.step(&bytes[..width-1]).unwrap(),Inspect::Read{offset,len} if offset==start as u64 && len==width));
        step = i.step(bytes).unwrap();
    }
    assert!(matches!(step,Inspect::Done{audio,..} if audio==n));
    bad(validate_metadata(&p, exact), "M.Padding");
    let clean = metadata(&[(1, &[0; 20]), (125, &[99; 7]), (4, &[0; 8])]);
    validate_metadata(&clean, exact).unwrap();
    for limits in [Limits { metadata_bytes: n - 5, ..exact }, Limits { metadata_blocks: 3, ..exact }] {
        bad(validate_metadata(&clean, limits), "B.Budget");
    }
    bad(Inspection::new(41, LIMIT).step(&[]), "X.Truncated");
    bad(validate_metadata(&clean[..clean.len() - 1], LIMIT), "X.Truncated");
}

fn tags(fields: &[&[u8]]) -> Vec<u8> {
    let mut out = b"\x02\0\0\0xy".to_vec();
    out.extend((fields.len() as u32).to_le_bytes());
    for &f in fields {
        out.extend((f.len() as u32).to_le_bytes());
        out.extend(f);
    }
    out
}
fn picture(kind: u32) -> Vec<u8> {
    let mut v = kind.to_be_bytes().to_vec();
    v.extend(9u32.to_be_bytes());
    v.extend(b"image/png");
    for value in [0u32, 32, 32, 24, 0, 3] {
        v.extend(value.to_be_bytes());
    }
    v.extend([4, 7, 1]);
    v
}

#[test]
fn metadata_payloads_and_uniqueness() {
    let comments = tags(&[b"Artist=one=two", b"ARTIST=\xc3\xb1", b"WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x80000000"]);
    let p = picture(3);
    let mut all = metadata(&[(1, &[]), (1, &[0]), (2, b"music"), (2, b"test"), (4, &comments), (5, &[]), (5, &[]), (6, &p), (6, &p), (126, b"abc")]);
    all.extend(b"ignore audio");
    validate_metadata(&all, LIMIT).unwrap();
    for (kind, payload, rule) in [
        (0, &[0; 34][..], "M.DuplicateInfo"),
        (3, &[], "T.DuplicateTable"),
        (4, &comments, "M.DuplicateTags"),
        (6, &picture(1), "M.Icon"),
        (6, &picture(2), "M.Icon"),
    ] {
        bad(validate_metadata(&metadata(&[(kind, payload), (kind, payload)]), LIMIT), rule);
    }
    bad(validate_metadata(&metadata(&[(127, &[])]), LIMIT), "M.Type127");
    bad(validate_metadata(&metadata(&[(2, b"abc")]), LIMIT), "M.Application");
    for field in [&b"a"[..], b"a=\xff", b"\x1f=1", b"\x7f=1", b"\xc3\xb1=a"] {
        bad(validate_metadata(&metadata(&[(4, &tags(&[field]))]), LIMIT), "M.Tags");
    }
    let mut broken = comments.clone();
    broken[4] = 255;
    bad(validate_metadata(&metadata(&[(4, &broken)]), LIMIT), "M.Tags");
    for (kind, data, at) in [(4, &comments, 0), (4, &comments, 6), (4, &comments, 10), (6, &p, 4), (6, &p, 17), (6, &p, 37)] {
        let mut broken = data.clone();
        broken[at..at + 4].fill(255);
        assert!(validate_metadata(&metadata(&[(kind, &broken)]), LIMIT).is_err());
    }
}

// Polynomial long division with explicit trailing zeros, test-side only.
fn remainder(input: &[u8], degree: usize, poly: u32) -> u16 {
    let mut r = 0;
    for b in input.iter().copied().chain(std::iter::repeat_n(0, degree / 8)) {
        for bit in (0..8).rev() {
            r = r * 2 + u32::from((b >> bit) & 1);
            if r >= 1 << degree {
                r ^= (1 << degree) | poly;
            }
        }
    }
    r as u16
}

#[derive(Default)]
struct Bits(Vec<bool>);
impl Bits {
    fn put(&mut self, width: usize, value: i64) {
        for shift in (0..width).rev() {
            self.0.push(value >> shift & 1 != 0);
        }
    }
    fn unary(&mut self, q: usize) {
        self.0.extend(std::iter::repeat_n(false, q));
        self.0.push(true);
    }
    fn sub(&mut self, kind: i64, wasted: usize) {
        self.put(7, kind);
        self.put(1, i64::from(wasted != 0));
        if wasted > 0 {
            self.unary(wasted - 1);
        }
    }
    fn constant(&mut self, width: usize, value: i64) {
        self.sub(0, 0);
        self.put(width, value);
    }
    fn raw(&mut self, width: usize, values: &[i64]) {
        self.sub(1, 0);
        for &v in values {
            self.put(width, v);
        }
    }
    fn rice(&mut self, k: usize, folded: u64) {
        self.unary((folded >> k) as usize);
        self.put(k, folded as i64);
    }
    fn residual_zero(&mut self) {
        self.put(6, 0);
        self.put(4, 15);
        self.put(5, 0);
    }
    fn pack(&self) -> Vec<u8> {
        self.0.chunks(8).map(|chunk| chunk.iter().enumerate().map(|(i, &b)| u8::from(b) << (7 - i)).sum()).collect()
    }
}
fn seal(mut header: Vec<u8>, bits: &Bits) -> Vec<u8> {
    header.push(remainder(&header, 8, 7) as u8);
    header.extend(bits.pack());
    header.extend(remainder(&header, 16, 0x8005).to_be_bytes());
    header
}
fn repair(frame: &mut [u8]) {
    let n = frame.len() - 2;
    let crc = remainder(&frame[..n], 16, 0x8005);
    frame[n..].copy_from_slice(&crc.to_be_bytes());
}
fn frame(variable: bool, number: u8, size: u8, assignment: u8, bits: &Bits) -> Vec<u8> {
    seal(vec![255, 248 + u8::from(variable), 96, assignment << 4, number, size - 1], bits)
}
fn simple(size: u8, bits: &Bits) -> Vec<u8> {
    frame(false, 0, size, 0, bits)
}
fn decoder(p: &[u8], len: usize, limits: Limits) -> Decoder {
    Decoder::new(prefix42(p).unwrap(), 42, 42 + len as u64, limits)
}
fn check(p: &[u8], audio: &[u8], want: &[Vec<i32>]) {
    let n = want[0].len();
    let mut out = vec![vec![GUARD; n + 2]; want.len()];
    let mut d = decoder(p, audio.len(), Limits { frame_bytes: audio.len(), work: audio.len() as u64 * 8, ..LIMIT });
    let mut scratch = vec![i64::MIN; n * want.len()];
    let f = d.decode(audio, &mut scratch, &mut out.iter_mut().map(Vec::as_mut_slice).collect::<Vec<_>>()).unwrap();
    assert_eq!((f.bytes, f.samples, f.work), (audio.len(), n, 8 * audio.len() as u64));
    for (values, expect) in out.iter().zip(want) {
        assert_eq!(&values[..n], expect);
        assert_eq!(values[n..], [GUARD; 2]);
    }
    assert_eq!((d.offset(), d.samples(), d.frames()), (42 + audio.len() as u64, n as u64, 1));
    d.finish().unwrap();
}
fn refuse(d: &mut Decoder, audio: &[u8], rule: &str) -> Fault {
    let before = (d.offset(), d.samples(), d.frames(), d.blocking());
    let mut out = [[GUARD; 256]; 2];
    let [a, b] = &mut out;
    let e = bad(d.decode(audio, &mut [0; 512], &mut [a, b]), rule);
    assert_eq!(before, (d.offset(), d.samples(), d.frames(), d.blocking()));
    assert!(out.iter().flatten().all(|&v| v == GUARD));
    e
}
fn reject(p: &[u8], audio: &[u8], rule: &str) -> Fault {
    refuse(&mut decoder(p, audio.len(), LIMIT), audio, rule)
}

#[test]
fn all_widths_and_independent_planes() {
    for w in 4..=32 {
        let edge = 1i64 << (w - 1);
        let values = [-edge, edge - 1, 0, -1, 1];
        let mut bits = Bits::default();
        bits.raw(w, &values);
        check(&mono(w as u8), &simple(5, &bits), &[values.map(|v| v as i32).to_vec()]);
    }
    for c in 1..=8 {
        let mut bits = Bits::default();
        let mut want = Vec::new();
        for i in 0..c {
            bits.constant(5, -i64::from(i));
            want.push(vec![-i32::from(i); 17]);
        }
        check(&info(16, 17, c, 5, 1, 17), &frame(false, 0, 17, c - 1, &bits), &want);
    }
}

#[test]
fn header_tables_and_maximum_block() {
    let mut bits = Bits::default();
    bits.constant(16, -61);
    for (code, size) in [0, 192, 576, 1152, 2304, 4608, 256, 65535, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768].into_iter().enumerate().skip(1) {
        let mut h = vec![255, 248, (code as u8) << 4, 8, 0];
        if code == 6 {
            h.push(255);
        }
        if code == 7 {
            h.extend([255, 254]);
        }
        check(&mono(16), &seal(h, &bits), &[vec![-61; size]]);
    }
    for (code, hz) in
        [1048575, 88200, 176400, 192000, 8000, 16000, 22050, 24000, 32000, 44100, 48000, 96000, 255000, 65535, 655350].into_iter().enumerate()
    {
        let mut h = vec![255, 248, 96 + code as u8, 0, 0, 0];
        match code {
            12 => h.push(255),
            13 | 14 => h.extend([255, 255]),
            _ => (),
        }
        check(&info(16, 16, 1, 16, hz, 1), &seal(h, &bits), &[vec![-61]]);
    }
    for (code, depth) in [(1, 8), (2, 12), (4, 16), (5, 20), (6, 24), (7, 32)] {
        let mut bits = Bits::default();
        bits.constant(depth, -77);
        check(&mono(depth as u8), &seal(vec![255, 248, 96, code * 2, 0, 0], &bits), &[vec![-77]]);
    }
}

#[test]
fn stereo_endpoints_parity_and_wasted_bits() {
    let p = info(16, 16, 2, 32, 48000, 0);
    let left = [i32::MIN, i32::MAX, -2, 3, 1, -1];
    let right = [i32::MAX, i32::MIN, 1, 6, 1, -1];
    let l = left.map(i64::from);
    let r = right.map(i64::from);
    let side: [i64; 6] = std::array::from_fn(|i| l[i] - r[i]);
    let mid: [i64; 6] = std::array::from_fn(|i| (l[i] + r[i]).div_euclid(2));
    for a in 8..=10 {
        let mut bits = Bits::default();
        match a {
            8 => {
                bits.raw(32, &l);
                bits.raw(33, &side);
            }
            9 => {
                bits.raw(33, &side);
                bits.raw(32, &r);
            }
            _ => {
                bits.raw(32, &mid);
                bits.raw(33, &side);
            }
        }
        check(&p, &frame(false, 0, 6, a, &bits), &[left.to_vec(), right.to_vec()]);
        let mut bad = Bits::default();
        bad.constant(32, 0);
        bad.constant(33, -(1i64 << 32));
        if a == 9 {
            bad = Bits::default();
            bad.constant(33, -(1i64 << 32));
            bad.constant(32, 0);
        }
        reject(&p, &frame(false, 0, 1, a, &bad), "F.ChannelRange");
    }
    let mut bits = Bits::default();
    bits.sub(0, 31);
    bits.put(1, -1);
    bits.sub(0, 31);
    bits.put(2, -1);
    check(&p, &frame(false, 0, 1, 8, &bits), &[vec![i32::MIN], vec![0]]);
    let mut bits = Bits::default();
    bits.sub(0, 2);
    bits.put(30, -1);
    bits.sub(0, 3);
    bits.put(30, 3);
    check(&p, &frame(false, 0, 1, 10, &bits), &[vec![8], vec![-16]]);
}

#[test]
fn polynomial_sequences_fixed_orders() {
    for order in 0..=4 {
        let mut bits = Bits::default();
        bits.sub(8 + order, 0);
        let values: Vec<i32> = (0..16i32).map(|i| if order == 0 { 0 } else { (i - 5).pow(order as u32 - 1) }).collect();
        for &v in &values[..order as usize] {
            bits.put(16, i64::from(v));
        }
        bits.residual_zero();
        check(&mono(16), &simple(16, &bits), &[values]);
    }
    // Fourth-order prediction near the positive endpoint exercises wide products.
    let mut b = Bits::default();
    b.sub(12, 0);
    for i in 0..4 {
        b.put(32, i64::from(i32::MAX) - i);
    }
    b.residual_zero();
    check(&mono(32), &simple(16, &b), &[(0..16).map(|i| i32::MAX - i).collect()]);
}

#[test]
fn residual_partitions_and_extremes() {
    let mut b = Bits::default();
    b.sub(9, 0);
    b.put(16, -3);
    b.put(2, 0);
    b.put(4, 2);
    b.put(4, 0);
    b.rice(0, 5);
    b.put(4, 15);
    b.put(5, 4);
    b.put(4, -8);
    b.put(4, 7);
    b.put(4, 15);
    b.put(5, 0);
    b.put(4, 2);
    b.rice(2, 10);
    b.rice(2, 3);
    check(&mono(16), &simple(8, &b), &[vec![-3, -6, -14, -7, -7, -7, -2, -4]]);
    let mut b = Bits::default();
    b.sub(8, 0);
    b.put(2, 1);
    b.put(4, 1);
    b.put(5, 30);
    b.rice(30, 0xfffffffe);
    b.rice(30, 0xfffffffd);
    b.put(5, 31);
    b.put(5, 31);
    b.put(31, -(1 << 30));
    b.put(31, (1 << 30) - 1);
    check(&mono(32), &simple(4, &b), &[vec![i32::MAX, -i32::MAX, -(1 << 30), (1 << 30) - 1]]);
    for (folded, rule) in [(0xffffffff, "F.ResidualRange"), (1 << 32, "F.Rice")] {
        let mut b = Bits::default();
        b.sub(8, 0);
        b.put(2, 1);
        b.put(4, 0);
        b.put(5, 30);
        b.rice(30, folded);
        reject(&mono(32), &simple(1, &b), rule);
    }
    let mut b = Bits::default();
    b.sub(9, 0);
    b.put(4, 7);
    b.put(10, 0);
    b.rice(0, 2);
    reject(&mono(4), &simple(2, &b), "F.SampleRange");
}

#[test]
fn linear_prediction_order_shift_and_sign() {
    let mut b = Bits::default();
    b.sub(33, 0);
    b.put(8, 7);
    b.put(8, -2);
    b.put(4, 2);
    b.put(5, 1);
    b.put(3, 1);
    b.put(3, -1);
    b.residual_zero();
    check(&mono(8), &simple(7, &b), &[vec![7, -2, -5, -2, 1, 1, 0]]);
    let mut b = Bits::default();
    b.sub(63, 0);
    for _ in 0..32 {
        b.put(32, 1 << 26);
    }
    b.put(4, 14);
    b.put(5, 15);
    for _ in 0..32 {
        b.put(15, -16384);
    }
    b.residual_zero();
    let mut want = vec![1 << 26; 32];
    want.push(-(1 << 30));
    check(&mono(32), &simple(33, &b), &[want]);
    let mut b = Bits::default();
    b.sub(32, 1);
    b.put(7, -44);
    b.put(4, 0);
    b.put(5, 0);
    b.put(1, -1);
    b.residual_zero();
    check(&mono(8), &simple(3, &b), &[vec![-88, 88, -88]]);
}

#[test]
fn invalid_subframe_fields_with_valid_checksums() {
    for (kind, n, rule) in
        [(2, 16, "U.SubType"), (7, 16, "U.SubType"), (13, 16, "U.SubType"), (31, 16, "U.SubType"), (12, 3, "F.Order"), (63, 31, "F.Order")]
    {
        let mut b = Bits::default();
        b.sub(kind, 0);
        reject(&mono(8), &simple(n, &b), rule);
    }
    let mut b = Bits::default();
    b.put(8, 128);
    reject(&mono(8), &simple(1, &b), "F.SubZero");
    let mut b = Bits::default();
    b.sub(0, 8);
    reject(&mono(8), &simple(1, &b), "F.Wasted");
    for (precision, shift, rule) in [(15, 0, "F.Precision"), (14, -16, "F.Shift"), (0, -1, "F.Shift")] {
        let mut b = Bits::default();
        b.sub(32, 0);
        b.put(8, 0);
        b.put(4, precision);
        b.put(5, shift);
        reject(&mono(8), &simple(2, &b), rule);
    }
    for (n, method, p, rule) in [
        (16, 2, 0, "U.Residual"),
        (16, 3, 0, "U.Residual"),
        (7, 0, 1, "F.Partition"),
        (4, 0, 2, "F.Partition"),
        (1, 0, 0, "F.Partition"),
        (16, 1, 15, "F.Partition"),
    ] {
        let mut b = Bits::default();
        b.sub(9, 0);
        b.put(8, 1);
        b.put(2, method);
        b.put(4, p);
        reject(&mono(8), &simple(n, &b), rule);
    }
}

#[test]
fn syntax_and_stable_fields() {
    let mut b = Bits::default();
    b.constant(16, 3);
    for (index, byte, rule) in [
        (2, 0, "U.BlockCode"),
        (2, 111, "F.RateCode"),
        (2, 105, "U.Rate"),
        (3, 2, "U.Depth"),
        (3, 6, "U.DepthCode"),
        (3, 16, "U.Channels"),
        (3, 176, "U.Assignment"),
        (3, 240, "U.Assignment"),
        (3, 1, "F.ReservedBit"),
        (3, 128, "F.Stereo"),
    ] {
        let mut h = vec![255, 248, 96, 0, 0, 0];
        h[index] = byte;
        let e = reject(&mono(16), &seal(h, &b), rule);
        if rule == "U.Rate" {
            assert_eq!(e.observed, Some(44_100));
            assert_eq!(e.short_frame_end(), None);
        }
        if rule == "F.ReservedBit" {
            assert_eq!((e.byte, e.bit), (45, 7));
        }
    }
    reject(&mono(16), &seal(vec![255, 248, 112, 0, 0, 255, 255], &b), "F.Block65536");
    for code in [
        &[128][..],
        &[191],
        &[192, 128],
        &[193, 191],
        &[255],
        &[194, 127],
        &[224, 159, 191],
        &[240, 143, 191, 191],
        &[248, 135, 191, 191, 191],
        &[252, 131, 191, 191, 191, 191],
        &[254, 130, 128, 128, 128, 128, 128],
    ] {
        let mut h = vec![255, 248, 96, 0];
        h.extend(code);
        h.push(0);
        reject(&mono(16), &seal(h, &b), "F.NumberCode");
    }
    for code in [
        &[194, 128][..],
        &[224, 160, 128],
        &[237, 160, 128],
        &[240, 144, 128, 128],
        &[248, 136, 128, 128, 128],
        &[252, 132, 128, 128, 128, 128],
        &[253, 191, 191, 191, 191, 191],
        &[254, 130, 128, 128, 128, 128, 128],
        &[254, 191, 191, 191, 191, 191, 191],
    ] {
        let mut h = vec![255, 249, 96, 0];
        h.extend(code);
        h.push(0);
        reject(&mono(16), &seal(h, &b), "F.Number");
    }
}

fn chunk(flag: bool, num: u8, n: u8) -> Vec<u8> {
    let mut b = Bits::default();
    b.constant(16, -42);
    frame(flag, num, n, 0, &b)
}
fn advance(d: &mut Decoder, span: &[u8], n: usize) -> usize {
    let mut out = [GUARD; 64];
    let f = d.decode(span, &mut [0; 64], &mut [&mut out]).unwrap();
    assert_eq!(f.samples, n);
    assert!(out[..n].iter().all(|&v| v == -42));
    assert!(out[n..].iter().all(|&v| v == GUARD));
    f.bytes
}

#[test]
fn commit_blocking_once_then_reject_later_contradictions() {
    for (flag, hi, next, second, last, wrong, observation) in [
        (false, 32, 16, 20, 36, 2, "HistoricalVariable"),
        (true, 16, 16, 16, 32, 2, "EqualBoundsVariableFlag"),
        (false, 32, 1, 16, 2, 32, ""),
        (true, 32, 16, 23, 39, 2, ""),
    ] {
        let p = info(16, hi, 1, 16, 48000, 19 + u64::from(second));
        let a = chunk(flag, 0, 16);
        let b = chunk(flag, next, second);
        let c = chunk(flag, last, 3);
        let bytes = [a.clone(), b.clone(), c.clone()].concat();
        let mut d = decoder(&p, bytes.len(), LIMIT);
        assert_eq!(advance(&mut d, &bytes, 16), a.len());
        refuse(&mut d, &chunk(flag, 7, second), "F.Number");
        refuse(&mut d, &chunk(!flag, next, second), "F.Strategy");
        let mut corrupt = b.clone();
        corrupt[9] ^= 1;
        refuse(&mut d, &corrupt, "F.FrameCRC");
        assert_eq!(advance(&mut d, &bytes[a.len()..], usize::from(second)), b.len());
        if !observation.is_empty() {
            assert_eq!(format!("{:?}", d.blocking()), observation);
        }
        refuse(&mut d, &chunk(flag, wrong, 3), "F.Number");
        refuse(&mut d, &chunk(!flag, last, 3), "F.Strategy");
        assert_eq!(advance(&mut d, &c, 3), c.len());
        assert_eq!(d.frames(), 3);
        assert_eq!(d.samples(), 19 + u64::from(second));
        d.finish().unwrap();
    }
}

#[test]
fn nominal_and_final_bounds() {
    let p = info(16, 32, 1, 16, 48000, 0);
    let a = chunk(false, 0, 20);
    check(&p, &chunk(false, 0, 1), &[vec![-42]]);
    let oversized = reject(&p, &chunk(false, 0, 33), "F.BlockMax");
    assert_eq!(oversized.observed, None);
    assert_eq!(oversized.short_frame_end(), None);
    refuse(&mut decoder(&p, a.len() * 2, LIMIT), &chunk(false, 0, 15), "F.BlockMin");
    for (count, size) in [(3, 19), (2, 21)] {
        let mut d = decoder(&p, a.len() * count, LIMIT);
        advance(&mut d, &a, 20);
        refuse(&mut d, &chunk(false, 1, size), "F.FixedSize");
    }
    let mut d = decoder(&p, a.len() * 2, LIMIT);
    advance(&mut d, &a, 20);
    advance(&mut d, &chunk(false, 1, 17), 17);
    d.finish().unwrap();
}

#[test]
fn checksum_positions_and_zero_padding() {
    let mut b = Bits::default();
    b.constant(5, -1);
    let a = simple(16, &b);
    assert_eq!(remainder(&a[..7], 8, 7), 0);
    assert_eq!(remainder(&a, 16, 0x8005), 0);
    let mut z = a.clone();
    z[6] ^= 1;
    repair(&mut z);
    let e = reject(&mono(5), &z, "F.HeaderCRC");
    assert_eq!((e.byte, e.bit), (48, 0));
    let mut z = a.clone();
    z[8] ^= 0x80;
    let e = reject(&mono(5), &z, "F.FrameCRC");
    assert_eq!((e.byte, e.bit), (51, 0));
    repair(&mut z);
    check(&mono(5), &z, &[vec![15; 16]]);
    let mut z = a.clone();
    z[8] |= 4;
    repair(&mut z);
    let e = reject(&mono(5), &z, "F.Pad");
    assert_eq!((e.byte, e.bit), (50, 5));
    let mut z = a;
    z[2] = 105;
    reject(&mono(5), &z, "F.HeaderCRC");
}

#[test]
fn resupply_from_origin_after_every_cut_and_storage_failure() {
    let p = mono(16);
    let mut bits = Bits::default();
    bits.sub(8, 0);
    bits.put(10, 0);
    bits.rice(0, 543);
    for _ in 1..16 {
        bits.rice(0, 0);
    }
    let a = simple(16, &bits);
    let mut d = decoder(&p, a.len(), LIMIT);
    for end in 0..a.len() {
        refuse(&mut d, &a[..end], "NeedMore");
        if end > 6 {
            reject(&p, &a[..end], "X.Truncated");
        }
    }
    for (ns, no) in [(15, 16), (16, 15)] {
        let mut out = [GUARD; 16];
        bad(d.decode(&a, &mut [0; 16][..ns], &mut [&mut out[..no]]), "B.Storage");
        assert_eq!(out, [GUARD; 16]);
        assert_eq!(d.offset(), 42);
    }
    bad(d.decode(&a, &mut [0; 16], &mut []), "B.Storage");
    let mut out = [GUARD; 16];
    d.decode(&a, &mut [0; 16], &mut [&mut out]).unwrap();
    assert_eq!(out[0], -272);
    assert_eq!(out[1..], [0; 15]);
    d.finish().unwrap();
    for bytes in [0, 1, 6, 12, a.len() - 1] {
        refuse(&mut decoder(&p, a.len(), Limits { frame_bytes: bytes, ..LIMIT }), &a, "B.Budget");
    }
    for work in [0, 1, 48, 121, 8 * a.len() as u64 - 1] {
        refuse(&mut decoder(&p, a.len(), Limits { work, ..LIMIT }), &a, "B.Budget");
    }
}

#[test]
fn end_conditions() {
    let a = chunk(false, 0, 16);
    for suffix in [&b"junk"[..], b"fLaC", &[0; 128], &[0; 1]] {
        let mut d = decoder(&mono(16), a.len() + suffix.len(), LIMIT);
        advance(&mut d, &a, 16);
        refuse(&mut d, suffix, "F.Trailing");
    }
    let mut tag = [0; 128];
    tag[..3].copy_from_slice(b"TAG");
    let mut d = decoder(&mono(16), a.len() + tag.len(), LIMIT);
    advance(&mut d, &a, 16);
    assert_eq!(refuse(&mut d, &tag, "N.TrailingTag").declared, Some(128));
    assert!(decoder(&mono(16), 0, LIMIT).finish().is_err());
    for (total, minimum, maximum, rule) in [(15, 0, 0, "F.Total"), (17, 0, 0, "F.Total")] {
        let mut p = info(16, 16, 1, 16, 48000, total);
        p[14] = minimum;
        p[17] = maximum;
        let mut d = decoder(&p, a.len(), LIMIT);
        let mut out = [GUARD; 16];
        match d.decode(&a, &mut [0; 16], &mut [&mut out]) {
            Ok(_) => {
                bad(d.finish(), rule);
            }
            Err(e) => {
                assert_eq!(e.rule, rule);
                assert_eq!(d.offset(), 42);
                assert_eq!(out, [GUARD; 16]);
            }
        }
    }
}

#[test]
fn exhaustive_single_bit_mutations_with_and_without_repair() {
    let p = mono(16);
    let mut b = Bits::default();
    b.sub(10, 0);
    b.put(16, -5);
    b.put(16, 4);
    b.put(2, 1);
    b.put(4, 0);
    b.put(5, 2);
    for i in 0..14 {
        b.rice(2, i);
    }
    let original = simple(16, &b);
    for pos in 0..8 * original.len() {
        for fix in [false, true] {
            let mut x = original.clone();
            x[pos / 8] ^= 1 << (pos % 8);
            if fix {
                x[6] = remainder(&x[..6], 8, 7) as u8;
                repair(&mut x);
            }
            let mut d = decoder(&p, x.len(), LIMIT);
            let mut out = [GUARD; 257];
            let state = d.blocking();
            match d.decode(&x, &mut [0; 256], &mut [&mut out]) {
                Ok(f) => {
                    assert!(fix);
                    assert!(f.bytes <= x.len());
                    assert_eq!(f.work, 8 * f.bytes as u64);
                    assert_eq!(d.offset(), 42 + f.bytes as u64);
                    assert!(out[f.samples..].iter().all(|&v| v == GUARD));
                }
                Err(_) => {
                    assert_eq!((d.offset(), d.frames(), d.samples(), d.blocking()), (42, 0, 0, state));
                    assert_eq!(out, [GUARD; 257]);
                }
            }
        }
    }
}

#[test]
fn variable_sample_numbers_cross_length_boundaries() {
    let p = info(16, 65535, 1, 16, 1, 65537);
    let mut b = Bits::default();
    b.constant(16, 21);

    let mut audio = Vec::new();
    for (num, size) in [(&[0][..], 128u16), (&[194, 128], 1920), (&[224, 160, 128], 63488), (&[240, 144, 128, 128], 1)] {
        let mut h = vec![255, 249, 112, 0];
        h.extend(num);
        h.extend((size - 1).to_be_bytes());
        audio.extend(seal(h, &b));
    }
    let mut d = decoder(&p, audio.len(), LIMIT);
    let mut scratch = vec![0; 63488];
    let mut out = vec![GUARD; 63488];
    for sample in [128, 2048, 65536, 65537] {
        let start = d.offset() as usize - 42;
        let f = d.decode(&audio[start..], &mut scratch, &mut [&mut out]).unwrap();
        assert!(out[..f.samples].iter().all(|&x| x == 21));
        assert_eq!(d.samples(), sample);
        out.fill(GUARD);
    }
    d.finish().unwrap();
}

#[test]
fn second_channel_error_does_not_publish_the_first() {
    let p = info(16, 16, 2, 8, 1, 0);
    let mut b = Bits::default();
    b.constant(8, 53);
    b.sub(9, 0);
    b.put(8, -128);
    b.put(10, 0);
    b.rice(0, 1);
    assert_eq!(reject(&p, &frame(false, 0, 2, 1, &b), "F.SampleRange").channel, Some(1));
    let mut b = Bits::default();
    b.constant(8, -76);
    b.constant(8, 53);
    let a = frame(false, 0, 2, 1, &b);
    let mut d = decoder(&p, a.len(), LIMIT);
    let mut out = [GUARD; 2];
    let mut short = [GUARD; 1];
    bad(d.decode(&a, &mut [0; 4], &mut [&mut out, &mut short]), "B.Storage");
    assert_eq!(out, [GUARD; 2]);
    assert_eq!(short, [GUARD; 1]);
    assert_eq!(d.frames(), 0);
}

fn bounded(low: u8, high: u8) -> Vec<u8> {
    let mut p = info(16, 16, 1, 16, 48000, 32);
    p[14] = low;
    p[17] = high;
    p
}

#[test]
fn declared_ranges_and_observed_extrema() {
    let fault = bad(prefix42(&bounded(43, 42)), "M.FrameRange");
    assert_eq!((fault.byte, fault.bit), (15, 0));
    let short = chunk(false, 0, 16);
    let mut bits = Bits::default();
    bits.raw(16, &[-42; 16]);
    let long = frame(false, 1, 16, 0, &bits);
    assert_eq!((short.len(), long.len()), (12, 42));
    let span = short.len() + long.len();
    for (lo, hi, loose) in
        [(0, 0, false), (12, 42, false), (12, 0, false), (0, 42, false), (0, 43, true), (11, 0, true), (11, 42, true), (12, 43, true), (11, 43, true)]
    {
        let mut d = decoder(&bounded(lo, hi), span, LIMIT);
        assert_eq!(d.observed_frame_bytes(), None);
        assert!(!d.bounds_conservative());
        advance(&mut d, &short, 16);
        assert_eq!(d.observed_frame_bytes(), Some((12, 12)));
        assert!(!d.bounds_conservative());
        advance(&mut d, &long, 16);
        d.finish().unwrap();
        assert_eq!(d.observed_frame_bytes(), Some((12, 42)));
        assert_eq!(d.bounds_conservative(), loose);
    }
    for (lo, hi) in [(13, 42), (13, 0), (0, 11)] {
        let mut d = decoder(&bounded(lo, hi), span, LIMIT);
        refuse(&mut d, &short, "F.FrameBytes");
        assert_eq!(d.observed_frame_bytes(), None);
        assert!(!d.bounds_conservative());
    }
    let mut d = decoder(&bounded(11, 41), span, LIMIT);
    advance(&mut d, &short, 16);
    refuse(&mut d, &long, "F.FrameBytes");
    assert_eq!(d.observed_frame_bytes(), Some((12, 12)));
    assert!(!d.bounds_conservative());
}

#[test]
fn tag_sizes_and_ordered_fields() {
    for (flags, total) in [(0, 141), (16, 151)] {
        let mut p = [0; 42];
        p[..10].copy_from_slice(&[73, 68, 51, 4, 0, flags, 0, 0, 1, 3]);
        assert_eq!(bad(prefix42(&p), "N.LeadingTag").declared, Some(total));
    }
    let payload = tags(&[
        b"Title=first=part",
        b"tITLE=second",
        b"waveformatextensible_channel_mask=0x00000003",
        b"WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x80000000",
        b"Empty=",
    ]);
    let parsed = Tags::new(&payload).unwrap();
    assert_eq!(parsed.lookup("TITLE"), Some("first=part"));
    assert_eq!(parsed.lookup("empty"), Some(""));
    assert_eq!(parsed.lookup("Ti"), None);
    assert_eq!(parsed.raw_mask(), Some("0x00000003"));
    assert_eq!(
        parsed.collect::<Vec<_>>(),
        [
            ("Title", "first=part"),
            ("tITLE", "second"),
            ("waveformatextensible_channel_mask", "0x00000003"),
            ("WAVEFORMATEXTENSIBLE_CHANNEL_MASK", "0x80000000"),
            ("Empty", "")
        ]
    );
    assert_eq!(Tags::new(&tags(&[])).unwrap().raw_mask(), None);
    assert!(Tags::new(&payload[..payload.len() - 1]).is_err());
}

#[test]
fn per_subframe_facts_follow_the_encoded_channels() {
    let p = info(16, 16, 2, 8, 1, 0);
    for method in 0..=1 {
        let mut b = Bits::default();
        b.sub(0, 2);
        b.put(6, -3);
        b.sub(8, 1);
        b.put(2, i64::from(method));
        b.put(4, 0);
        b.put(4 + usize::from(method), 0);
        b.rice(0, 2);
        let a = frame(false, 0, 1, 8, &b);
        let mut d = decoder(&p, a.len(), LIMIT);
        let mut left = [GUARD];
        let mut right = [GUARD];
        let f = d.decode(&a, &mut [0; 2], &mut [&mut left, &mut right]).unwrap();
        assert_eq!((left, right), ([-12], [-14]));
        let first = f.subframes[0].as_ref().unwrap();
        let second = f.subframes[1].as_ref().unwrap();
        assert_eq!((first.wasted, first.rice_method), (2, None));
        assert_eq!((second.wasted, second.rice_method), (1, Some(method)));
        assert!(f.subframes[2..].iter().all(Option::is_none));
        d.finish().unwrap();
    }
}

#[path = "pins/edges.rs"]
mod edges;
#[path = "pins/seek.rs"]
mod seek;

#[path = "pins/cost.rs"]
mod cost;
