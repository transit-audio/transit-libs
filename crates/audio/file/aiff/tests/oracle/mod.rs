//! Synthetic qualification data. Run with rustc --edition 2024 --test oracle.rs.
//! Ranges are absolute and half open. All sample arrays are interleaved.
//! Test-side construction only. No dependency on a codec or its serialization.
use std::ops::Range;

pub type Tag = [u8; 4];
pub const VERSION: u32 = 0xa2805140;
pub const HZ: [u8; 10] = [0x40, 0x0e, 0xbb, 0x80, 0, 0, 0, 0, 0, 0];

pub fn hex(s: &str) -> Vec<u8> {
    s.split_ascii_whitespace()
        .flat_map(|part| {
            assert_eq!(part.len() % 2, 0);
            (0..part.len()).step_by(2).map(move |i| u8::from_str_radix(&part[i..i + 2], 16).unwrap())
        })
        .collect()
}

pub fn chunk(id: Tag, data: &[u8]) -> Vec<u8> {
    let mut v = id.to_vec();
    v.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
    v.extend(data);
    if data.len() % 2 == 1 {
        v.push(0);
    }
    v
}

pub fn form(kind: Tag, children: &[Vec<u8>]) -> Vec<u8> {
    let mut v = kind.to_vec();
    for child in children {
        v.extend(child);
    }
    chunk(*b"FORM", &v)
}

pub fn common(channels: u16, frames: u32, bits: u16, code: Option<Tag>, name: &[u8]) -> Vec<u8> {
    let mut v = channels.to_be_bytes().to_vec();
    v.extend(frames.to_be_bytes());
    v.extend(bits.to_be_bytes());
    v.extend(HZ);
    if let Some(code) = code {
        v.extend(code);
        v.push(u8::try_from(name.len()).unwrap());
        v.extend(name);
        if name.len().is_multiple_of(2) {
            v.push(0);
        }
    }
    chunk(*b"COMM", &v)
}

pub fn sound(bytes: &[u8]) -> Vec<u8> {
    chunk(*b"SSND", &[&[0; 8][..], bytes].concat())
}

pub fn file(channels: u16, frames: u32, bits: u16, code: Option<Tag>, data: &[u8]) -> Vec<u8> {
    let c = common(channels, frames, bits, code, b"");
    let s = sound(data);
    if code.is_some() { form(*b"AIFC", &[chunk(*b"FVER", &VERSION.to_be_bytes()), c, s]) } else { form(*b"AIFF", &[c, s]) }
}

pub const PCM: [Option<Tag>; 4] = [None, Some(*b"NONE"), Some(*b"twos"), Some(*b"sowt")];

pub struct Integer {
    pub file: Vec<u8>,
    pub code: Option<Tag>,
    pub bits: u16,
    pub stride: usize,
    pub samples: [i32; 6],
    pub audio: Range<usize>,
    pub first_warning: Option<(usize, usize)>,
}

// Two three-channel frames. Negative full scale always has just the top bit set.
// Positive maximum is the remaining significant bits. -1 has all significant bits set.
pub fn integers() -> impl Iterator<Item = Integer> {
    PCM.into_iter().flat_map(|code| {
        (1u16..=32).flat_map(move |bits| {
            let width = usize::from(bits.div_ceil(8));
            let unused = width * 8 - usize::from(bits);
            let mut zero = vec![0; width];
            let mut min = zero.clone();
            min[0] = 128;
            let mut minus_one = vec![255; width];
            minus_one[width - 1] <<= unused;
            let mut max = minus_one.clone();
            max[0] -= 128;
            let scale = 1i64 << (bits - 1);
            let lo = (-scale) as i32;
            let hi = (scale - 1) as i32;
            let start = if code.is_some() { 72 } else { 54 };
            if code == Some(*b"sowt") {
                for word in [&mut min, &mut max, &mut minus_one, &mut zero] {
                    word.reverse();
                }
            }
            (0..=usize::from(unused > 0)).map(move |dirty| {
                let mut payload = [&min[..], &zero, &max, &max, &minus_one, &min].concat();
                if dirty == 1 {
                    let low = if code == Some(*b"sowt") { 0 } else { width - 1 };
                    payload[4 * width + low] |= 1;
                    payload[5 * width + low] |= 1;
                }
                Integer {
                    file: file(3, 2, bits, code, &payload),
                    code,
                    bits,
                    stride: width * 3,
                    samples: [lo, 0, hi, hi, -1, lo],
                    audio: start..start + 6 * width,
                    first_warning: (dirty == 1).then_some((1, 1)), // strict yields frame 0 only
                }
            })
        })
    })
}

pub const F32: [u32; 12] =
    [0, 0x80000000, 1, 0x807fffff, 0x00800000, 0x40000000, 0xff7fffff, 0x7f7fffff, 0x7f800000, 0xff800000, 0x7fc12345, 0xff800123];
pub const F64: [u64; 10] = [
    0,
    0x8000000000000000,
    1,
    0x800fffffffffffff,
    0x4000000000000000,
    0x7fefffffffffffff,
    0x7ff0000000000000,
    0xfff0000000000000,
    0x7ff800000000cafe,
    0xfff0000000000123,
];
pub fn floats() -> [(Tag, Vec<u8>); 4] {
    let small = hex("00000000 80000000 00000001 807fffff 00800000 40000000 ff7fffff 7f7fffff
                   7f800000 ff800000 7fc12345 ff800123");
    let large = hex("0000000000000000 8000000000000000 0000000000000001 800fffffffffffff
                   4000000000000000 7fefffffffffffff 7ff0000000000000 fff0000000000000
                   7ff800000000cafe fff0000000000123");
    [*b"fl32", *b"FL32", *b"fl64", *b"FL64"]
        .map(|t| (t, if t[2] == b'3' { file(2, 6, 32, Some(t), &small) } else { file(2, 5, 64, Some(t), &large) }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rate {
    Hz(u32),
    Fraction,
    Overflow,
    Invalid,
    PositiveSubnormal,
    Zero,
    Negative,
    Nonfinite,
}
// For all normal rows preserve (M, exponent - 16446) and duration frames / (M * 2^power).
pub const RATES: &[(u16, u64, Rate)] = &[
    (0x3fff, 0x8000000000000000, Rate::Hz(1)),
    (0x400e, 0xbb7fffffffffffff, Rate::Fraction),
    (0x400e, 0xbb80000000000000, Rate::Hz(48000)),
    (0x400e, 0xbb80000000000001, Rate::Fraction),
    (0x401e, 0xffffffff00000000, Rate::Hz(u32::MAX)),
    (0x401f, 0x8000000000000000, Rate::Overflow),
    (0x7ffe, u64::MAX, Rate::Overflow),
    (1, 0x8000000000000000, Rate::Fraction),
    (1, 1, Rate::Invalid),
    (0, 1, Rate::PositiveSubnormal),
    (0, 0, Rate::Zero),
    (0xbfff, 0x8000000000000000, Rate::Negative),
    (0x7fff, 0x8000000000000000, Rate::Nonfinite),
    (0x7fff, u64::MAX, Rate::Nonfinite),
];
pub fn rate_file(e: u16, m: u64) -> Vec<u8> {
    let mut v = file(1, 1, 8, None, &[128]);
    v[28..30].copy_from_slice(&e.to_be_bytes());
    v[30..38].copy_from_slice(&m.to_be_bytes());
    v
}

// Input has two trailing bytes. A forward-only reader needs replay for sound.
// SSND header starts at 12, body 20..38, offset bytes 28..30, two mono
// 24-bit frames 30..36, block slack 36..38. ANNO twice, NAME once.
// Metadata payloads 3 + 0 + 2 bytes. External pad 49..50. Five children.
// Exact duration 1/24000 s. No speaker layout supplied.
pub fn reordered() -> Vec<u8> {
    hex("464f524d 00000056 41494646
         53534e44 00000012 00000002 00000008 aabb 800000 7fffff ccdd
         414e4e4f 00000003 010203 00
         4e414d45 00000000
         434f4d4d 00000012 0001 00000002 0018 400ebb80000000000000
         414e4e4f 00000002 0405 dead")
}

pub fn valid_empty() -> Vec<Vec<u8>> {
    let c = common(1, 0, 16, None, b"");
    let mut v = vec![form(*b"AIFF", &[c]), file(1, 0, 16, None, &[])];
    for n in [0, 1, 2, 3, 254, 255] {
        let mut name = vec![b'x'; n];
        if n >= 4 {
            name[..4].copy_from_slice(b"fl64");
        }
        v.push(form(*b"AIFC", &[common(1, 0, 16, Some(*b"sowt"), &name), chunk(*b"FVER", &VERSION.to_be_bytes())]));
    }
    v
}

#[derive(Debug, PartialEq, Eq)]
pub enum Issue {
    Missing(Tag),
    Duplicate(Tag),
    Version(u32),
    Encoding(Tag),
    Width,
    Channels,
    ParentOverrun,
    Offset,
    ShortSound,
    Name,
}
pub fn invalid() -> Vec<(Vec<u8>, Issue, usize)> {
    use Issue::*;
    let c = common(1, 1, 8, None, b"");
    let s = sound(&[0]);
    let v = chunk(*b"FVER", &VERSION.to_be_bytes());
    let cc = common(1, 0, 16, Some(*b"NONE"), b"");
    let mut cases = vec![
        (form(*b"AIFF", &[]), Missing(*b"COMM"), 12),
        (form(*b"AIFF", std::slice::from_ref(&c)), Missing(*b"SSND"), 38),
        (form(*b"AIFC", std::slice::from_ref(&cc)), Missing(*b"FVER"), 44),
        (form(*b"AIFF", &[c.clone(), s.clone(), c.clone()]), Duplicate(*b"COMM"), 56),
        (form(*b"AIFF", &[c, s.clone(), s]), Duplicate(*b"SSND"), 56),
        (form(*b"AIFC", &[v.clone(), cc.clone(), v]), Duplicate(*b"FVER"), 56),
        (form(*b"AIFC", &[chunk(*b"FVER", &[0; 4]), cc]), Version(0), 20),
        (file(0, 0, 16, None, &[]), Channels, 20),
        (file(1, 0, 0, None, &[]), Width, 26),
        (file(1, 0, 33, None, &[]), Width, 26),
        (file(1, 1, 24, None, &[1, 2]), ShortSound, 42),
    ];
    for t in [*b"Fl32", *b"fL64", *b"None", *b"SOWT", *b"TwoS", [0, 255, 0, 1]] {
        cases.push((file(1, 0, 32, Some(t), &[]), Encoding(t), 50));
    }
    for t in [*b"fl32", *b"FL32", *b"fl64", *b"FL64"] {
        cases.push((file(1, 0, 16, Some(t), &[]), Width, 38));
    }
    let mut bad = file(1, 0, 16, Some(*b"NONE"), &[]);
    bad[54] = 2;
    cases.push((bad, Name, 54));
    let mut bad = file(1, 0, 16, None, &[]);
    bad[49] = 1;
    cases.push((bad, Offset, 46));
    let mut bad = file(1, 0, 16, None, &[]);
    bad[45] = 10;
    cases.push((bad, ParentOverrun, 42));
    cases
}

// A sparse extent is evidence of existence even where reads are forbidden.
// Only the two listed parts are accessible. Never synthesize zeros in holes.
pub struct Sparse {
    pub parts: [(u64, Vec<u8>); 2],
    pub end: u64,
    pub frames: u32,
    pub audio: Range<u64>,
    pub extension: bool,
}
impl Sparse {
    pub fn request(&self, at: u64, len: usize) -> Option<&[u8]> {
        self.parts.iter().find_map(|(start, v)| {
            let i = usize::try_from(at.checked_sub(*start)?).ok()?;
            v.get(i..i.checked_add(len)?)
        })
    }
}
pub fn annotation() -> Sparse {
    Sparse {
        parts: [(0, hex("464f524d 80000026 41494646 414e4e4f 80000000")), (0x80000014, common(1, 0, 16, None, b""))],
        end: 0x8000002e,
        frames: 0,
        audio: 0..0,
        extension: true,
    }
}
// mono16, SSND before COMM. Strict fails at FORM.length if extension is true.
pub fn sparse_sound(extended: bool) -> Sparse {
    let (length, frames, ssnd) = if extended { (0xfffffffeu32, 2147483624u32, 0xffffffd8u32) } else { (0x7ffffffeu32, 1073741800u32, 0x7fffffd8u32) };
    let end = u64::from(length) + 8;
    let mut head = b"FORM".to_vec();
    head.extend(length.to_be_bytes());
    head.extend(b"AIFFSSND");
    head.extend(ssnd.to_be_bytes());
    head.extend([0; 8]);
    Sparse { parts: [(0, head), (end - 26, common(1, frames, 16, None, b""))], end, frames, audio: 28..end - 26, extension: extended }
}

// Every source cut and destination capacity, including empty halves.
// At a partial frame, completed is a floor. The remainder must either be
// retained and accounted for or offered again. A final EOF there is an error.
pub fn splits(bytes: usize, frames: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..=bytes).flat_map(move |i| (0..=frames).map(move |j| (i, j)))
}
pub fn sequential<T: Copy>(samples: &[T], channels: usize, frame: usize) -> Option<&[T]> {
    let start = frame.checked_mul(channels)?;
    samples.get(start..start.checked_add(channels)?)
}

// Explicit output bytes for mono [minimum,-1,maximum]. COMM precedes SSND.
// Equivalent permitted orders can compare each child separately.
pub fn exports() -> [(u16, Vec<u8>); 3] {
    [
        (
            16,
            hex("464f524d 00000034 41494646 434f4d4d 00000012 0001 00000003
                 0010 400ebb80000000000000 53534e44 0000000e 00000000 00000000
                 8000 ffff 7fff"),
        ),
        (
            24,
            hex("464f524d 00000038 41494646 434f4d4d 00000012 0001 00000003
                 0018 400ebb80000000000000 53534e44 00000011 00000000 00000000
                 800000 ffffff 7fffff 00"),
        ),
        (
            32,
            hex("464f524d 0000003a 41494646 434f4d4d 00000012 0001 00000003
                 0020 400ebb80000000000000 53534e44 00000014 00000000 00000000
                 80000000 ffffffff 7fffffff"),
        ),
    ]
}
// Stereo first four F32 frames. Empty description assumed for this byte layout.
pub fn float_export() -> Vec<u8> {
    hex("464f524d 00000060 41494643 46564552 00000004 a2805140
         434f4d4d 00000018 0002 00000004 0020 400ebb80000000000000 666c3332 0000
         53534e44 00000028 00000000 00000000
         00000000 80000000 00000001 807fffff 00800000 40000000 ff7fffff 7f7fffff")
}

#[derive(Debug, PartialEq, Eq)]
pub enum Fit {
    Frames,
    Sound,
    Form,
    Ceiling,
    Ok { bytes: u64, extension: bool },
}
pub fn fit(existing: u32, additional: u64, stride: u32, overhead: u32, extended: bool, ceiling: u64) -> Fit {
    let frames = u128::from(existing) + u128::from(additional);
    if frames > u128::from(u32::MAX) {
        return Fit::Frames;
    }
    let payload = frames * u128::from(stride);
    let limit = if extended { 0xffffffff } else { 0x7fffffff };
    let form = u128::from(overhead) + payload + payload % 2;
    if payload + 8 > limit {
        return Fit::Sound;
    }
    if form > limit {
        return Fit::Form;
    }
    if form + 8 > u128::from(ceiling) {
        return Fit::Ceiling;
    }
    Fit::Ok { bytes: (form + 8) as u64, extension: form > 0x7fffffff }
}

// Inject failure before each recorded destination operation, and after
// each proper prefix of every write, including pad and count patches.
// Pass None for seek and flush, Some(n) for write. No run may report completion.
pub fn failures(trace: &[Option<usize>]) -> impl Iterator<Item = (usize, usize)> + '_ {
    trace.iter().enumerate().flat_map(|(i, n)| (0..n.unwrap_or(1)).map(move |k| (i, k)))
}
pub const PATCHES: [Range<usize>; 3] = [4..8, 22..26, 42..46];
pub const LIMITS: [&str; 11] =
    ["extent", "inspection", "children", "metadata bytes", "descriptors", "requests", "channels", "frames", "block bytes", "scratch", "work"];
// Use observed peak for scratch and cumulative use for counters on a fixed trace.
pub fn boundaries(used: u64) -> impl Iterator<Item = (u64, bool)> {
    [(used, true)].into_iter().chain(used.checked_sub(1).map(|n| (n, false)))
}
pub fn mutations(seed: &[u8]) -> impl Iterator<Item = Vec<u8>> + '_ {
    (0..seed.len()).flat_map(move |i| {
        (0..8).map(move |bit| {
            let mut v = seed.to_vec();
            v[i] ^= 1 << bit;
            v
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depths_and_orders() {
        assert_eq!(integers().count(), 240);
        for x in integers() {
            let audio = &x.file[x.audio.clone()];
            assert_eq!(audio.len(), 2 * x.stride);
            if x.bits == 12 && x.first_warning.is_some() {
                assert_eq!(audio[8..10], if x.code == Some(*b"sowt") { [1 + 0xf0, 255] } else { [255, 0xf1] });
            }
            if x.bits == 1 {
                assert_eq!(x.samples, [-1, 0, 0, 0, -1, -1]);
            }
            for (n, expected) in x.samples.as_chunks::<3>().0.iter().map(<[i32; 3]>::as_slice).enumerate() {
                assert_eq!(sequential(&x.samples, 3, n), Some(expected));
            }
            assert_eq!(sequential(&x.samples, 3, usize::MAX), None);
            for (cut, capacity) in splits(audio.len(), 2) {
                let done = capacity.min(cut / x.stride);
                assert_eq!([&audio[..done * x.stride], &audio[done * x.stride..]].concat(), audio);
                assert!(done == capacity || cut - done * x.stride < x.stride);
            }
        }
    }

    #[test]
    fn exact_words() {
        for (code, v) in floats() {
            if code[2] == b'3' {
                assert_eq!(v[72..], F32.into_iter().flat_map(u32::to_be_bytes).collect::<Vec<_>>());
            } else {
                assert_eq!(v[72..], F64.into_iter().flat_map(u64::to_be_bytes).collect::<Vec<_>>());
            }
        }
        for &(e, m, r) in RATES {
            let v = rate_file(e, m);
            if e == 0x400e {
                assert_eq!((m as f64) / ((1u64 << 48) as f64), 48000.0);
                assert_eq!(v[28..38] == HZ, r == Rate::Hz(48000));
            }
        }
    }

    #[test]
    fn structure() {
        let v = reordered();
        assert_eq!(v.len(), 96);
        assert_eq!(&v[94..], &[0xde, 0xad]);
        assert_eq!(&v[30..36], &[128, 0, 0, 127, 255, 255]);
        assert_eq!(&v[58..62], b"COMM");
        assert_eq!(mutations(&v).count(), 768);
        for v in valid_empty() {
            assert_eq!(v.len() % 2, 0);
            assert_eq!(u32::from_be_bytes(v[4..8].try_into().unwrap()) as usize + 8, v.len());
        }
        for (v, issue, at) in invalid() {
            match issue {
                Issue::Missing(_) => assert_eq!(at, v.len()),
                Issue::Duplicate(t) | Issue::Encoding(t) => assert_eq!(v[at..at + 4], t),
                _ => assert!(at < v.len()),
            }
        }
    }

    #[test]
    fn sparse_and_limits() {
        for x in [annotation(), sparse_sound(false), sparse_sound(true)] {
            let (start, tail) = &x.parts[1];
            assert_eq!(x.end, *start + tail.len() as u64);
            assert_eq!(x.request(*start, 4), Some(&b"COMM"[..]));
            assert_eq!(x.request(*start - 1, 1), None);
            assert_eq!(x.request(u64::MAX, 2), None);
            if x.frames > 0 {
                assert_eq!(x.audio.end - x.audio.start, 2 * u64::from(x.frames));
                let n = u64::from(x.frames);
                let query = |k| fit(1, k, 2, 46, x.extension, u64::MAX);
                for _ in 0..2 {
                    assert_eq!(query(n), Fit::Form);
                    assert_eq!(query(n - 1), Fit::Ok { bytes: x.end, extension: x.extension });
                }
            }
        }
        assert_eq!(fit(0, u64::MAX, 2, 46, true, u64::MAX), Fit::Frames);
        assert_eq!(fit(0, 3, 3, 46, false, 63), Fit::Ceiling);
        assert_eq!(fit(0, 3, 3, 46, false, 64), Fit::Ok { bytes: 64, extension: false });
        assert_eq!(boundaries(0).count(), 1);
        assert_eq!(boundaries(5).collect::<Vec<_>>(), [(5, true), (4, false)]);
    }

    #[test]
    fn completed_bytes_and_faults() {
        for (bits, v) in exports() {
            let end = 54 + 3 * usize::from(bits / 8);
            assert_eq!(v, file(1, 3, bits, None, &v[54..end]));
            assert_eq!(fit(0, 3, u32::from(bits / 8), 46, false, u64::MAX), Fit::Ok { bytes: v.len() as u64, extension: false });
        }
        let f = float_export();
        assert_eq!(f, file(2, 4, 32, Some(*b"fl32"), &floats()[0].1[72..104]));
        let trace = [Some(54), Some(9), Some(1), None, Some(4), None, Some(4), None, Some(4)];
        assert_eq!(failures(&trace).count(), 79);
    }
}
