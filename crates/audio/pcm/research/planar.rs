#![forbid(unsafe_code)]
#[allow(dead_code)]
#[path = "../../file-aiff/tests/oracle/mod.rs"]
mod oracle;
use aiff::*;
use std::{hint::black_box as bb, time::Instant};

fn limits() -> Limits {
    let m = u64::MAX;
    Limits {
        extent: m,
        inspected: m,
        skipped: m,
        chunks: m,
        metadata_bytes: m,
        descriptors: m,
        requests: m,
        channels: m,
        frames: m,
        block_bytes: m,
        scratch: m,
        work: m,
    }
}

pub(crate) fn unpack<const N: usize, const BE: bool, const FLOAT: bool>(mut b: [u8; N]) -> Sample {
    if BE {
        b.reverse();
    }
    match (N, FLOAT) {
        (2, false) => Sample::Signed(i16::from_le_bytes(b.as_slice().try_into().unwrap()) as i32),
        (3, false) => Sample::Signed(i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8),
        (4, false) => Sample::Signed(i32::from_le_bytes(b.as_slice().try_into().unwrap())),
        (4, true) => Sample::Float32(u32::from_le_bytes(b.as_slice().try_into().unwrap())),
        (8, true) => Sample::Float64(u64::from_le_bytes(b.as_slice().try_into().unwrap())),
        _ => unreachable!(),
    }
}

pub(crate) fn convert<const N: usize>(w: Sample) -> f32 {
    match w {
        Sample::Signed(x) => x as f32 * (1.0 / (1u64 << (8 * N - 1)) as f32),
        Sample::Float32(x) => f32::from_bits(x),
        Sample::Float64(x) => f64::from_bits(x) as f32,
    }
}

fn planar<const N: usize>(words: &[Sample], channels: usize, out: &mut [f32]) {
    let frames = out.len() / channels;
    for (i, f) in words.chunks_exact(channels).enumerate() {
        for (c, &w) in f.iter().enumerate() {
            out[c * frames + i] = convert::<N>(w);
        }
    }
}

pub(crate) fn input<const N: usize, const BE: bool, const FLOAT: bool>(ch: usize, frames: usize) -> (Vec<u8>, Vec<u32>) {
    let n = ch * frames;
    let mut storage = vec![0; 1 + n * N];
    let bytes = &mut storage[1..];
    let mut want = vec![0u32; n];
    let mut seed = 0x35f9_8341u32;
    for (i, b) in bytes.chunks_exact_mut(N).enumerate() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let x = match i {
            0 => i32::MIN,
            1 => i32::MAX,
            2 => 0,
            3 => -1,
            _ => seed as i32,
        };
        let expected = if FLOAT {
            let t = if i == 0 { -0.0 } else { f64::from(x) / 1_073_741_824.0 };
            if N == 4 {
                b.copy_from_slice(&(t as f32).to_le_bytes());
            } else {
                b.copy_from_slice(&t.to_le_bytes());
            }
            t as f32
        } else {
            let code = x >> (32 - 8 * N);
            b.copy_from_slice(&code.to_le_bytes()[..N]);
            (f64::from(code) / ((1u64 << (8 * N - 1)) as f64)) as f32
        };
        if BE {
            b.reverse();
        }
        want[(i % ch) * frames + i / ch] = expected.to_bits();
    }
    (storage, want)
}

fn trial<const N: usize, const BE: bool, const FLOAT: bool>(ch: usize, frames: usize) {
    let n = ch * frames;
    let (storage, want) = input::<N, BE, FLOAT>(ch, frames);
    let bytes = &storage[1..];
    let tag = match (FLOAT, BE, N) {
        (false, true, _) => Some(None),
        (false, false, _) => Some(Some(*b"sowt")),
        (true, true, 4) => Some(Some(*b"fl32")),
        (true, true, 8) => Some(Some(*b"fl64")),
        _ => None,
    };
    let file = tag.map(|code| oracle::file(ch as u16, frames as u32, (8 * N) as u16, code, bytes));
    let mut inspector = Inspector::new(SizeMode::Strict, limits(), None, None);
    if let Some(f) = file.as_ref() {
        while inspector.layout().is_none() {
            let offset = inspector.need().unwrap().offset;
            inspector.feed(offset, &f[offset as usize..], true).unwrap();
        }
    }
    let layout = inspector.layout();
    let mut scratch = vec![0; ch * N];
    let mut words = vec![Sample::Signed(0); n];
    let mut out = vec![0.0; n];
    let paths = if layout.is_some() { 3 } else { 2 };
    let mut times: [Vec<f64>; 3] = Default::default();
    let loops = (131072 / n).max(1);
    for round in 0..21 {
        for j in 0..paths {
            let path = (round + j) % paths;
            out.fill(f32::NAN);
            let start = Instant::now();
            for _ in 0..loops {
                let src = bb(&*bytes);
                match path {
                    0 => {
                        for (f, b) in src.as_chunks::<N>().0.chunks_exact(ch).enumerate() {
                            for (c, &word) in b.iter().enumerate() {
                                out[c * frames + f] = convert::<N>(unpack::<N, BE, FLOAT>(word));
                            }
                        }
                    }
                    1 => {
                        for (dst, &word) in words.iter_mut().zip(src.as_chunks::<N>().0) {
                            *dst = unpack::<N, BE, FLOAT>(word);
                        }
                        planar::<N>(bb(&words), ch, &mut out);
                    }
                    _ => {
                        let l = layout.unwrap();
                        let mut reader = Reader::new(l, Padding::Warn, limits(), &mut scratch).unwrap();
                        let p = reader.read(l.sound.as_ref().unwrap().audio.start, src, false, &mut words).unwrap();
                        assert_eq!(p.produced, frames);
                        planar::<N>(bb(&words), ch, &mut out);
                    }
                }
                bb(&out);
            }
            let elapsed = start.elapsed().as_nanos() as f64 / (n * loops) as f64;
            for (i, (&x, &y)) in out.iter().zip(&want).enumerate() {
                assert_eq!(x.to_bits(), y, "path {path}, index {i}");
            }
            if round >= 3 {
                times[path].push(elapsed);
            }
        }
    }
    for (path, v) in times.iter_mut().take(paths).enumerate() {
        v.sort_by(f64::total_cmp);
        println!(
            "planar {}{}{} {ch} {frames} {path} {:.4} {:.4} {:.4} {:.4}",
            if FLOAT { "f" } else { "i" },
            8 * N,
            if BE { "be" } else { "le" },
            v[0],
            v[4],
            (v[8] + v[9]) / 2.,
            v[13]
        );
    }
}
fn main() {
    for ch in [1, 2, 8, 17, 64] {
        for frames in [64, 4096, 65536] {
            if frames * ch > 1048576 {
                continue;
            }
            macro_rules! both {
                ($n:literal,$float:literal) => {{
                    trial::<$n, true, $float>(ch, frames);
                    trial::<$n, false, $float>(ch, frames);
                }};
            }
            both!(2, false);
            both!(3, false);
            both!(4, false);
            both!(4, true);
            both!(8, true);
        }
    }
}
