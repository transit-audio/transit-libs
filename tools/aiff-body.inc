#[allow(dead_code)]
#[path = "../crates/audio/file-aiff/tests/oracle/mod.rs"]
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
fn report(name: &str, samples: usize, mut measure: impl FnMut() -> u128) {
    let mut values = Vec::new();
    for i in 0..16 {
        let ns = measure() as f64 / samples as f64;
        if i > 0 {
            values.push(ns)
        }
    }
    values.sort_by(f64::total_cmp);
    println!("{name},{:.5},{:.5},{:.5},{:.5}", values[0], values[3], values[7], values[11]);
}
pub fn main() {
    for (name, bits, code) in [
        ("in24", 24, Some(*b"in24")),
        ("in32", 32, Some(*b"in32")),
        ("sowt32", 32, Some(*b"sowt")),
        ("pcm8", 8, None),
        ("pcm16", 16, None),
        ("pcm24", 24, None),
        ("pcm32", 32, None),
        ("sowt", 16, Some(*b"sowt")),
        ("fl32", 32, Some(*b"fl32")),
        ("fl64", 64, Some(*b"fl64")),
        ("pcm12", 12, None),
        ("pcm20", 20, None),
    ] {
        for ch in [1usize, 2] {
            for block in [4096usize, 1, 64] {
                let frames = match block {
                    1 => 8192,
                    64 => 65536,
                    _ => 262144,
                };
                let width = (bits as usize).div_ceil(8);
                let mut data: Vec<u8> = (0..frames * ch * width).map(|i| (i * 37 + 11) as u8).collect();
                if bits % 8 != 0 {
                    for word in data.chunks_exact_mut(width) {
                        word[width - 1] &= 0xf0;
                    }
                }
                let file = oracle::file(ch as u16, frames as u32, bits, code, &data);
                let mut ins = Inspector::new(SizeMode::Strict, limits(), None, None);
                while ins.layout().is_none() {
                    let offset = ins.need().unwrap().offset;
                    ins.feed(offset, &file[offset as usize..], true).unwrap();
                }
                let l = ins.layout().unwrap();
                let start = l.sound.as_ref().unwrap().audio.start;
                let mut out = vec![Sample::Signed(0); block * ch];
                let mut scratch = [0; 16];
                report(&format!("read{block}-{name}-{ch}"), frames * ch, || {
                    let mut r = Reader::new(l, Padding::Warn, limits(), &mut scratch).unwrap();
                    let t = Instant::now();
                    for (i, chunk) in data.chunks_exact(block * ch * width).enumerate() {
                        let p = r.read(start + (i * chunk.len()) as u64, bb(chunk), false, &mut out).unwrap();
                        assert_eq!(p.produced, block);
                        bb(&out);
                    }
                    t.elapsed().as_nanos()
                });
            }
        }
    }
}
