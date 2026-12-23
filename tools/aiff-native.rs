#![forbid(unsafe_code)]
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
struct Mem(Vec<u8>);
impl Sink for Mem {
    type Failure = ();
    fn write_at(&mut self, at: u64, data: &[u8]) -> Result<usize, ()> {
        let at = at as usize;
        self.0[at..at + data.len()].copy_from_slice(data);
        Ok(data.len())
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
fn main() {
    for (name, bits, code) in [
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
            let frames = 262144;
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
            let mut out = vec![Sample::Signed(0); 4096 * ch];
            let mut scratch = [0; 16];
            report(&format!("read-{name}-{ch}"), frames * ch, || {
                let mut r = Reader::new(l, Padding::Warn, limits(), &mut scratch).unwrap();
                let t = Instant::now();
                for (i, chunk) in data.chunks_exact(4096 * ch * width).enumerate() {
                    let p = r.read(start + (i * chunk.len()) as u64, bb(chunk), false, &mut out).unwrap();
                    assert_eq!(p.produced, 4096);
                    bb(&out);
                }
                t.elapsed().as_nanos()
            });
        }
    }
    for (fmt, width) in [(Format::Aiff16, 2), (Format::Aiff24, 3), (Format::Aiff32, 4), (Format::AifcFloat32, 4)] {
        for frames in [480usize, 4096] {
            let n = 2 * frames;
            let reps = 262144 / n;
            let mut words: Vec<_> = (0..n)
                .map(|i| if fmt == Format::AifcFloat32 { Sample::Float32((i as f32 / 97.).to_bits()) } else { Sample::Signed((i as i16) as i32) })
                .collect();
            let mut scratch = vec![0; n * width];
            for reject in [false, true] {
                if reject {
                    words[0] = Sample::Float64(0);
                }
                report(&format!("write-{fmt:?}-{frames}-{reject}"), n * reps, || {
                    let mut w = Writer::new(Mem(vec![0; n * width * reps + 100]), fmt, 2, 48000.try_into().unwrap(), SizeMode::Strict, limits());
                    w.begin().unwrap();
                    let t = Instant::now();
                    for _ in 0..reps {
                        let result = w.append(2, frames as u32, bb(&words), bb(&mut scratch));
                        assert_eq!(bb(result).is_err(), reject);
                    }
                    let ns = t.elapsed().as_nanos();
                    assert_eq!(w.accepted(), if reject { 0 } else { (frames * reps) as u32 });
                    w.finish().unwrap();
                    bb(w.into_inner());
                    ns
                });
            }
        }
    }
}
