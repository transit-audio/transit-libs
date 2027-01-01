//! Independent synthetic G2 qualification. Include as a test module and call
//! qualify::<Bridge>(), hostile::<Bridge>(), million_read::<Bridge>() and
//! million_write::<Bridge>() from separate tests. All allocation is test-only.
#![forbid(unsafe_code)]
use std::{vec, vec::Vec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Input,
    Output,
    Chunks,
    Tracks,
    TrackBytes,
    Events,
    Payload,
    Ticks,
}
pub type Ceiling = Option<(Limit, u64)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Signature,
    Unsupported(u16),
    Malformed,
    Profile,
    Limit(Limit, u64),
    Interrupted(usize),
    Unclosed(usize),
    EarlyTerminal,
    ExclusiveData,
    Short(u64, u64),   // declared and physically available payload bytes
    Count(u16, usize), // declared and observed track counts
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    pub problem: Problem,
    pub offset: usize,
    pub track: Option<usize>,
    pub event: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub format: u16,
    pub division: u16,
    pub tracks: u16,
    pub count: usize,
    pub events: Vec<Event>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub track: usize,
    pub ordinal: usize,
    pub offset: usize,
    pub delta: u32,
    pub tick: u64,
    // Explicit channel status and data, or FF + type + raw payload,
    // or F0/F7 + raw payload. Omit wire length. Include all extensions.
    pub identity: Vec<u8>,
    pub continuation: bool,
}

pub trait Adapter {
    // None means no test ceiling. Set all unrelated limits to their maxima.
    fn read(input: &[u8], limit: Ceiling) -> Result<Report, Fault>;
    fn count(input: &[u8]) -> Result<usize, Fault>;
    // Use a validated source. The ceiling applies to the canonical writer.
    fn rewrite(input: &[u8], limit: Ceiling, dest: &mut [u8]) -> Result<usize, Fault>;
    // Format 1, PPQ 96, one track, delta 128 program change C5 03,
    // delta 0 program change C5 7F, no explicit end.
    fn compose(limit: Ceiling, dest: &mut [u8]) -> Result<usize, Fault>;
}

const END: &[u8] = &[0, 255, 47, 0];
fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [id.as_slice(), &(data.len() as u32).to_be_bytes(), data].concat()
}
fn header(fmt: u16, n: u16, div: u16) -> Vec<u8> {
    chunk(b"MThd", &[fmt.to_be_bytes(), n.to_be_bytes(), div.to_be_bytes()].concat())
}
fn file(body: &[u8]) -> Vec<u8> {
    [header(0, 1, 96), chunk(b"MTrk", body)].concat()
}
fn terminated(body: &[u8]) -> Vec<u8> {
    file(&[body, END].concat())
}

fn expect<A: Adapter>(input: &[u8], limit: Ceiling, p: Problem, at: Option<usize>, event: Option<usize>) {
    let f = A::read(input, limit).expect_err("invalid input accepted");
    assert_eq!(f.problem, p, "{input:02x?}");
    if let Some(at) = at {
        assert_eq!(f.offset, at, "{input:02x?}");
    }
    if let Some(e) = event {
        assert_eq!((f.track, f.event), (Some(0), Some(e)), "{input:02x?}");
    }
}

fn canonical<A: Adapter>(input: &[u8], expected: &[u8]) {
    for src in [input, expected] {
        let mut buf = vec![0xa5; expected.len() + 13];
        let n = A::rewrite(src, None, &mut buf).unwrap();
        assert_eq!(n, expected.len());
        assert_eq!(&buf[..n], expected);
        assert_eq!(&buf[n..], &[0xa5; 13]);
        let mut small = vec![0x5a; n - 1];
        assert!(A::rewrite(src, None, &mut small).is_err());
        assert!(small.iter().all(|&b| b == 0x5a));
    }
    let mut original = A::read(input, None).unwrap();
    let mut replay = A::read(expected, None).unwrap();
    for ev in original.events.iter_mut().chain(&mut replay.events) {
        ev.offset = 0;
    }
    assert_eq!(original, replay);
}

fn headers<A: Adapter>() {
    use Problem::*;
    let good = file(END);
    for n in 0..good.len() {
        let f = A::read(&good[..n], None).unwrap_err();
        if n < 4 {
            assert_eq!(f.problem, Signature);
        } else if n != 14 {
            assert_eq!(f.offset, n, "prefix {n}");
        }
    }
    expect::<A>(b"RIFFxxxx", None, Signature, None, None);
    for n in 0..6 {
        expect::<A>(&chunk(b"MThd", &vec![0; n]), None, Malformed, None, None);
    }
    for fmt in [2, 3, 65535] {
        expect::<A>(&header(fmt, 1, 1), None, Unsupported(fmt), Some(8), None);
    }
    for (fmt, n, div) in [(0, 0, 1), (0, 2, 1), (1, 0, 1), (0, 1, 0), (0, 1, 0xe800), (0, 1, 0xe601), (0, 1, 0xffff)] {
        expect::<A>(&header(fmt, n, div), None, Malformed, None, None);
    }
    for rate in [-24i8, -25, -29, -30] {
        for ticks in [1, 255] {
            let div = u16::from_be_bytes([rate as u8, ticks]);
            expect::<A>(&header(1, 1, div), None, Unsupported(div), Some(12), None);
        }
    }
    expect::<A>(&header(1, 65535, 1), None, Count(65535, 0), None, None);
    expect::<A>(&[good.clone(), chunk(b"MTrk", END)].concat(), None, Count(1, 2), None, None);
    expect::<A>(&[good.clone(), header(1, 1, 1)].concat(), None, Malformed, None, None);
    for n in 1..8 {
        let tail = [good.as_slice(), &b"Xtra0000"[..n]].concat();
        assert_eq!(A::read(&tail, None).unwrap_err().offset, tail.len());
    }
    for id in [b"MThd", b"Xtra", b"MTrk"] {
        let mut bytes = if id == b"MThd" { vec![] } else { header(0, 1, 96) };
        bytes.extend(id);
        bytes.extend([255; 4]);
        bytes.push(1);
        expect::<A>(&bytes, Some((self::Limit::Chunks, 1)), Short(u32::MAX.into(), 1), Some(bytes.len()), None);
    }
    let mut raw = chunk(b"MThd", &[0, 1, 0, 2, 127, 255, 0, 255, 88]);
    raw.extend(chunk(b"abcd", &[]));
    let a = chunk(b"MTrk", &[129, 0, 255, 47, 0]);
    let b = chunk(b"MTrk", &[3, 255, 47, 0]);
    raw.extend(&a);
    raw.extend(chunk(b"Xtra", &[1, 2, 3]));
    raw.extend(&b);
    raw.extend(chunk(b"Tail", &[5]));
    canonical::<A>(&raw, &[header(1, 2, 32767), a, b].concat());
    let r = A::read(&raw, None).unwrap();
    assert_eq!((r.format, r.tracks, r.division, r.count), (1, 2, 32767, 2));
    assert_eq!((r.events[0].tick, r.events[1].tick, r.events[1].track, r.events[1].ordinal), (128, 3, 1, 0));
    let cross = [header(1, 2, 1), chunk(b"MTrk", &[0, 192, 1, 0, 255, 47, 0]), chunk(b"MTrk", &[0, 1, 0, 255, 47, 0])].concat();
    assert!(A::read(&cross, None).is_err());
}
fn channels<A: Adapter>() {
    let mut wire = Vec::new();
    let mut shortest = Vec::new();
    let mut events = Vec::new();
    let mut tick = 0;
    for s in 0x80..=0xef {
        for (j, d) in [0u8, 127, 1].into_iter().enumerate() {
            let mut id = vec![s, d];
            if !(0xc0..=0xdf).contains(&s) {
                id.push(127 - d);
            }
            tick += u64::from(d);
            events.push(Event {
                track: 0,
                ordinal: events.len(),
                offset: 22 + wire.len(),
                delta: d.into(),
                tick,
                identity: id.clone(),
                continuation: false,
            });
            wire.push(d);
            wire.extend(&id[usize::from(j == 2)..]);
            shortest.push(d);
            shortest.extend(&id[usize::from(j != 0)..]);
        }
        for i in 1..if (0xc0..=0xdf).contains(&s) { 2 } else { 3 } {
            let mut bad = [0, s, 1, 1];
            bad[i + 1] = 128;
            expect::<A>(&terminated(&bad), None, Problem::Malformed, Some(23 + i), Some(0));
        }
    }
    events.push(Event { track: 0, ordinal: events.len(), offset: 22 + wire.len(), delta: 0, tick, identity: vec![255, 47], continuation: false });
    let src = terminated(&wire);
    assert_eq!(A::read(&src, None).unwrap().events, events);
    canonical::<A>(&src, &terminated(&shortest));
    for s in 240..=254 {
        if s != 240 && s != 247 {
            expect::<A>(&terminated(&[0, s]), None, Problem::Malformed, Some(23), Some(0));
        }
    }
    for reset in [&[0, 255, 1, 0][..], &[0, 240, 1, 247], &[0, 247, 0], &[0, 240, 0, 0, 247, 1, 247]] {
        let prefix = [&[0, 192, 1][..], reset].concat();
        let valid = terminated(&[&prefix[..], &[0, 192, 2]].concat());
        canonical::<A>(&valid, &valid);
        expect::<A>(&terminated(&[&prefix[..], &[0, 2]].concat()), None, Problem::Malformed, Some(23 + prefix.len()), None);
    }
}

fn variable<A: Adapter>() {
    // Independent hand-written encodings. The last column holds the exact value.
    let pairs: &[(&[u8], u32)] = &[
        (&[0], 0),
        (&[127], 127),
        (&[129, 0], 128),
        (&[255, 127], 16383),
        (&[129, 128, 0], 16384),
        (&[255, 255, 127], 2097151),
        (&[129, 128, 128, 0], 2097152),
        (&[255, 255, 255, 127], 268435455),
    ];
    for &(digits, n) in pairs {
        for pad in 0..=4 - digits.len() {
            let raw = [&vec![128; pad][..], digits].concat();
            for prefix in [&[][..], &[0, 255, 127], &[0, 247], &[0, 240]] {
                if !prefix.is_empty() && n > 16384 {
                    continue;
                }
                let suffix = if prefix.is_empty() {
                    vec![192, 1]
                } else {
                    let mut payload = vec![2; n as usize];
                    if prefix[1] == 240 {
                        payload.extend([0, 247, 1, 247]);
                    }
                    payload
                };
                let src = terminated(&[prefix, &raw, &suffix].concat());
                if pad > 0 && n < 128 {
                    assert!(A::read(&src, None).is_err());
                    continue;
                }
                let expected = terminated(&[prefix, digits, &suffix].concat());
                canonical::<A>(&src, &expected);
                let r = A::read(&src, None).unwrap();
                if prefix.is_empty() {
                    assert_eq!(r.events[0].delta, n);
                } else {
                    assert_eq!(r.events[0].identity.len(), prefix.len() - 1 + n as usize);
                }
            }
        }
    }
    for prefix in [&[][..], &[0, 255, 127], &[0, 247], &[0, 240]] {
        for n in 1..=3 {
            let src = file(&[prefix, &vec![128; n]].concat());
            assert_eq!(A::read(&src, None).unwrap_err().offset, src.len());
        }
        assert!(A::read(&terminated(&[prefix, &[129, 128, 128, 128, 0]].concat()), None).is_err());
        if !prefix.is_empty() {
            let src = file(&[prefix, &[255, 255, 255, 127, 1]].concat());
            expect::<A>(&src, Some((Limit::Payload, 0)), Problem::Short(268435455, 1), Some(src.len()), Some(0));
        }
    }
}

fn exclusive<A: Adapter>() {
    use Problem::*;
    let good = terminated(&[1, 240, 0, 2, 247, 0, 3, 255, 1, 1, 255, 4, 247, 2, 127, 247, 5, 247, 5, 240, 247, 128, 255, 0]);
    canonical::<A>(&good, &good);
    let r = A::read(&good, None).unwrap();
    assert_eq!(r.events.iter().map(|e| e.continuation).collect::<Vec<_>>(), [false, true, false, true, false, false]);
    assert_eq!(r.events[3].tick, 10);
    for s in [240, 144, 192] {
        expect::<A>(&terminated(&[0, 240, 0, 0, s, 0, 0]), None, Interrupted(23), Some(26), Some(1));
    }
    for s in 128..=255 {
        expect::<A>(&terminated(&[0, 240, 2, s, 1]), None, if s == 247 { EarlyTerminal } else { ExclusiveData }, Some(25), Some(0));
        expect::<A>(&terminated(&[0, 240, 0, 0, 247, 2, s, 1]), None, if s == 247 { EarlyTerminal } else { ExclusiveData }, Some(28), Some(1));
    }
    for open in [&[0, 240, 0][..], &[0, 240, 1, 1, 0, 247, 0]] {
        expect::<A>(&terminated(open), None, Unclosed(23), None, None);
    }
}

fn meta<A: Adapter>() {
    let valid: &[(u8, &[u8])] =
        &[(0, &[255, 255]), (32, &[15]), (81, &[0, 0, 1]), (84, &[23, 59, 59, 23, 99]), (88, &[0, 255, 0, 255]), (89, &[249, 1]), (47, &[])];
    for &(t, data) in valid {
        for len in 0..=data.len() + 2 {
            let mut event = vec![0, 255, t, len as u8];
            event.extend(data);
            event.resize(4 + len, 255);
            let input = if t == 47 { file(&event) } else { terminated(&event) };
            if len < data.len() {
                assert!(A::read(&input, None).is_err());
            } else {
                canonical::<A>(&input, &input);
            }
        }
    }
    for t in 0..=255 {
        if valid.iter().any(|&(k, _)| k == t) {
            continue;
        }
        let input = terminated(&[0, 255, t, 2, 0, 255]);
        if t < 128 {
            canonical::<A>(&input, &input);
        } else {
            expect::<A>(&input, None, Problem::Malformed, Some(24), Some(0));
        }
    }
    for (code, rate) in [(0, 24), (32, 25), (64, 30), (96, 30)] {
        for (i, x) in [(0, code + 24), (0, 128), (1, 60), (2, 60), (3, rate), (4, 100)] {
            let mut e = [0, 255, 84, 5, code + 23, 59, 59, rate - 1, 99];
            assert!(A::read(&terminated(&e), None).is_ok());
            e[i + 4] = x;
            assert!(A::read(&terminated(&e), None).is_err());
        }
    }
    for bad in [&[][..], &[0, 192, 1], &[0, 255, 47, 0, 0], &[0, 255, 47, 0, 0, 255, 47, 0], &[0, 144, 1], &[0, 255], &[0, 255, 1, 3, 0]] {
        assert!(A::read(&file(bad), None).is_err());
    }
    for bad in [
        &[0, 255, 32, 1, 16][..],
        &[0, 255, 89, 2, 248, 0],
        &[0, 255, 89, 2, 8, 1],
        &[0, 255, 89, 2, 7, 2],
        &[1, 255, 3, 0],
        &[1, 255, 0, 2, 0, 0],
        &[0, 192, 1, 0, 255, 0, 2, 0, 0],
    ] {
        assert!(A::read(&terminated(bad), None).is_err());
    }
    expect::<A>(&terminated(&[0, 255, 81, 3, 0, 0, 0]), None, Problem::Profile, None, Some(0));
    let late = terminated(&[0, 144, 1, 0, 1, 255, 84, 5, 0, 0, 0, 0, 0]);
    canonical::<A>(&late, &late);
    let names = terminated(&[0, 255, 3, 0, 0, 255, 3, 1, 255]);
    canonical::<A>(&names, &names);
    let mut multi = [header(1, 2, 1), chunk(b"MTrk", END)].concat();
    multi.extend(&late[14..]);
    assert!(A::read(&multi, None).is_err());
    multi.truncate(26);
    multi.extend(&terminated(&[0, 255, 81, 3, 0, 0, 1, 0, 255, 81, 3, 255, 255, 255, 0, 255, 88, 4, 0, 255, 0, 255, 0, 255, 89, 2, 7, 1])[14..]);
    canonical::<A>(&multi, &multi);
}
fn limits<A: Adapter>() {
    use Limit::*;
    let input = terminated(&[3, 255, 1, 2, 0, 255, 4, 192, 1]);
    for (what, n) in [(Input, input.len() as u64), (Chunks, 2), (Tracks, 1), (TrackBytes, 13), (Events, 3), (Payload, 2), (Ticks, 7)] {
        A::read(&input, Some((what, n))).unwrap();
        expect::<A>(&input, Some((what, n - 1)), Problem::Limit(what, n - 1), None, None);
    }
    expect::<A>(b"bad", Some((Input, 2)), Problem::Limit(Input, 2), None, None);
    expect::<A>(&header(1, 65535, 1), Some((Tracks, 1)), Problem::Limit(Tracks, 1), None, None);
    let many = [header(1, 2, 1), chunk(b"MTrk", END), chunk(b"Xtra", &[]), chunk(b"MTrk", END)].concat();
    expect::<A>(&many, Some((Events, 1)), Problem::Limit(Events, 1), None, None);
    expect::<A>(&many, Some((Chunks, 3)), Problem::Limit(Chunks, 3), None, None);
    let mut dest = [0xab; 64];
    let gold = [header(1, 1, 96), chunk(b"MTrk", &[129, 0, 197, 3, 0, 127, 0, 255, 47, 0])].concat();
    for limit in [(Output, gold.len() as u64 - 1), (Events, 2), (TrackBytes, 9), (Ticks, 127), (Chunks, 1), (Tracks, 0)] {
        assert!(A::compose(Some(limit), &mut dest).is_err());
        assert_eq!(dest, [0xab; 64]);
    }
    assert!(A::compose(None, &mut dest[..gold.len() - 1]).is_err());
    assert_eq!(dest, [0xab; 64]);
    let len = A::compose(Some((Output, gold.len() as u64)), &mut dest).unwrap();
    assert_eq!(&dest[..len], gold);
    assert!(dest[len..].iter().all(|&x| x == 0xab));
    assert_eq!(A::count(&dest[..len]), Ok(3));
}

pub fn qualify<A: Adapter>() {
    headers::<A>();
    channels::<A>();
    variable::<A>();
    exclusive::<A>();
    meta::<A>();
    limits::<A>();
}

pub fn hostile<A: Adapter>() {
    let mut state = 0x538b_e201u32;
    let mut draw = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 24) as u8
    };
    let base = terminated(&[0, 192, 1, 0, 1, 0, 255, 2, 1, 128, 0, 240, 0, 1, 247, 1, 247]);
    for i in 0..32768 {
        let n = usize::from(draw());
        let random: Vec<_> = (0..n).map(|_| draw()).collect();
        let input = match i % 5 {
            0 => random,
            1 => file(&random),
            2 => terminated(&random),
            3 => [header(1, 1, 1), random].concat(),
            _ => {
                let mut bytes = base.clone();
                bytes[n % base.len()] = draw();
                bytes
            }
        };
        let first = A::read(&input, None);
        assert_eq!(first, A::read(&input, None), "case {i}");
        if first.is_ok() {
            let mut out = vec![0; input.len() * 2 + 64];
            let n = A::rewrite(&input, None, &mut out).unwrap();
            canonical::<A>(&input, &out[..n]);
        }
    }
    for i in 0..base.len() {
        assert!(A::read(&base[..i], None).is_err());
    }
}

fn million(explicit: bool) -> Vec<u8> {
    let mut body = Vec::with_capacity(3_000_001);
    for i in 0..999_999 {
        body.push(1);
        if explicit || i == 0 {
            body.push(0xd0);
        }
        body.push((i & 127) as u8);
    }
    terminated(&body)
}
pub fn million_read<A: Adapter>() {
    assert_eq!(A::count(&million(false)), Ok(1_000_000));
}
pub fn million_write<A: Adapter>() {
    let expected = million(false);
    let mut out = vec![0; expected.len()];
    assert_eq!(A::rewrite(&million(true), None, &mut out), Ok(expected.len()));
    assert!(out == expected);
}
