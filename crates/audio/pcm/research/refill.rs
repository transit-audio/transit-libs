#![forbid(unsafe_code)]
#[allow(dead_code)]
mod planar;
#[allow(dead_code)]
#[path = "../../file-wav/tests/oracle/q_fixtures.rs"]
mod q_fixtures;
#[allow(dead_code)]
#[path = "../../file-wav/tests/oracle/q_model.rs"]
mod q_model;
use std::{hint::black_box as bb, time::Instant};
use wav::*;
const REV: Revision = Revision(17);

fn inspect(bytes: &[u8]) -> Selection {
    let mut descriptors = [Descriptor::EMPTY; 3];
    let mut findings = [Finding::EMPTY; 4];
    let mut i = Inspector::new(REV, 0, Some(bytes.len() as u64), Limits::UNLIMITED, &mut descriptors, &mut [], &mut findings).unwrap();
    while let Status::Need(Need::Bytes(span)) = i.report().status {
        i.submit(Window { revision: REV, at: span.start, bytes: &bytes[span.start as usize..span.end as usize] }).unwrap();
    }
    let r = i.report();
    assert!(r.clean(), "{r:?}");
    i.select(REV, 0, r.audio.unwrap()).unwrap()
}

fn write<const N: usize, const FLOAT: bool>(bytes: &[u8], out: &mut [f32], first: usize) {
    let (left, right) = out.split_at_mut(out.len() / 2);
    let (pairs, tail) = bytes.as_chunks::<N>();
    assert!(tail.is_empty() && pairs.len().is_multiple_of(2));
    for (f, pair) in pairs.chunks_exact(2).enumerate() {
        let decode = |b| planar::convert::<N>(planar::unpack::<N, false, FLOAT>(b));
        left[first + f] = decode(pair[0]);
        right[first + f] = decode(pair[1]);
    }
}

fn refill<const N: usize, const FLOAT: bool>(s: Selection, bytes: &[u8], split: bool, out: &mut [f32]) {
    let l = s.layout();
    assert_eq!(l.channels, 2);
    assert_eq!(l.stored_bytes as usize, N);
    assert_eq!(l.valid_bits as usize, N * 8);
    assert_eq!(l.representation, if FLOAT { Representation::Float } else { Representation::SignedPcm });
    let mut scratch = [0; 16];
    let mut cursor = s.cursor(REV, &mut scratch[..2 * N], Limits::UNLIMITED).unwrap();
    let n = (out.len() / 2) as u64;
    let cut = if split { bytes.len() / 2 + 1 } else { bytes.len() };
    let mut done = 0;
    let mut used = 0;
    for chunk in [&bytes[..cut], &bytes[cut..]] {
        if chunk.is_empty() {
            continue;
        }
        let d = cursor
            .read(
                Window { revision: REV, at: s.range().start + used, bytes: chunk },
                Request { start: done, count: n - done, capacity: n - done, confirmed_end: None },
            )
            .unwrap();
        let first = done as usize;
        if !d.staged.is_empty() {
            write::<N, FLOAT>(d.staged, out, first);
        }
        write::<N, FLOAT>(d.direct, out, first + usize::from(!d.staged.is_empty()));
        used += d.consumed;
        done += d.delivered;
    }
    assert_eq!((done, used), (n, bytes.len() as u64));
    bb(cursor.usage());
}
fn trial<const N: usize, const FLOAT: bool>(frames: usize) {
    let (storage, want) = planar::input::<N, false, FLOAT>(2, frames);
    let fmt = q_fixtures::basic(if FLOAT { 3 } else { 1 }, 2, 48000, (8 * N) as u16);
    let image = q_fixtures::simple(0, fmt, &storage[1..], FLOAT.then_some(frames as u32));
    let file = &image.bytes;
    let selection = inspect(file);
    let mut out = vec![0.; frames * 2];
    let loops = 65536 / frames;
    let mut times: [Vec<f64>; 5] = Default::default();
    for round in 0..25 {
        for j in 0..5 {
            let path = (round + j) % 5;
            out.fill(f32::NAN);
            let start = Instant::now();
            for _ in 0..loops {
                let file = bb(file);
                let s = if path >= 3 { inspect(file) } else { bb(selection) };
                let span = s.range();
                let src = &file[span.start as usize..span.end as usize];
                if path == 0 {
                    write::<N, FLOAT>(src, &mut out, 0)
                } else {
                    refill::<N, FLOAT>(s, src, path == 2 || path == 4, &mut out)
                }
                bb(&out);
            }
            let ns = start.elapsed().as_secs_f64() * 1e9 / (frames * 2 * loops) as f64;
            assert!(out.iter().map(|x| x.to_bits()).eq(want.iter().copied()), "path {path}");
            if round >= 5 {
                times[path].push(ns);
            }
        }
    }
    for (path, v) in times.iter_mut().enumerate() {
        v.sort_by(f64::total_cmp);
        let ty = if FLOAT { 'f' } else { 'i' };
        println!("refill {ty}{} {frames} {path} {:.4} {:.4} {:.4} {:.4} {:.4}", 8 * N, v[0], v[4], (v[9] + v[10]) / 2., v[14], v[18]);
    }
}
fn main() {
    for frames in [64, 2048, 4096, 65536] {
        trial::<2, false>(frames);
        trial::<3, false>(frames);
        trial::<4, false>(frames);
        trial::<4, true>(frames);
        trial::<8, true>(frames);
    }
}
