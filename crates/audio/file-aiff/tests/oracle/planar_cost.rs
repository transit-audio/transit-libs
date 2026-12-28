use super::*;
use std::hint::black_box;
use std::time::Instant;

const MARK: u32 = 0x7fc0beef;
const TRIALS: usize = 6;

#[derive(Clone, Copy)]
enum Path {
    Raw,
    Control,
    Planar,
}

impl Path {
    fn name(self) -> &'static str {
        match self {
            Self::Raw => "raw_convert",
            Self::Control => "raw_convert_control",
            Self::Planar => "signed_planar",
        }
    }
}

struct Input {
    file: Vec<u8>,
    frames: usize,
    channels: usize,
    width: u16,
    little: bool,
    offset: usize,
    stride: usize,
    expected: Vec<u32>,
}

impl Input {
    fn new(frames: usize, channels: usize, width: u16, little: bool) -> Self {
        let size = usize::from(width / 8);
        let stride = channels * size;
        let scale = 1_i64 << (width - 1);
        let mut payload = Vec::with_capacity(frames * stride);
        let mut expected = Vec::with_capacity(frames * channels);
        for i in 0..frames * channels {
            let code = match i % 131 {
                0 => 0,
                1 => -scale,
                2 => scale - 1,
                3 => -1,
                4 => 1,
                5 if width == 32 => 16_777_217,
                6 if width == 32 => -16_777_219,
                _ => ((i as i64 * 1_664_525 + 1_013_904_223) % (2 * scale)) - scale,
            };
            expected.push(((code as f64 / scale as f64) as f32).to_bits());
            if little {
                payload.extend_from_slice(&(code as i32).to_le_bytes()[..size]);
            } else {
                payload.extend_from_slice(&(code as i32).to_be_bytes()[4 - size..]);
            }
        }
        let tag = little.then_some(*b"sowt");
        let file = o::file(channels as u16, frames as u32, width, tag, &payload);
        let offset = if little { 72 } else { 54 };
        assert_eq!(&file[offset..offset + payload.len()], payload.as_slice());
        Self { file, frames, channels, width, little, offset, stride, expected }
    }

    fn inspect_header(&self) -> Inspector<'static> {
        let mut inspector = Inspector::new(SizeMode::Strict, limits(), Some(self.file.len() as u64), None);
        for _ in 0..=self.offset {
            if inspector.layout().is_some() {
                return inspector;
            }
            let at = inspector.need().unwrap().offset;
            inspector.feed(at, &self.file[at as usize..self.offset], false).unwrap();
        }
        panic!("header did not converge")
    }

    fn first_bytes(&self, split: bool) -> usize {
        if split { self.frames / 2 * self.stride + 1 } else { self.frames * self.stride }
    }
}

struct Storage {
    left: Vec<f32>,
    right: Vec<f32>,
    samples: Vec<Sample>,
    scratch: [u8; 8],
}

impl Storage {
    fn new(src: &Input) -> Self {
        Self {
            left: vec![0.0; src.frames],
            right: vec![0.0; src.frames],
            samples: vec![Sample::Float64(0); src.frames * src.channels],
            scratch: [0; 8],
        }
    }

    fn reset(&mut self) {
        self.left.fill(f32::from_bits(MARK));
        self.right.fill(f32::from_bits(MARK));
        self.samples.fill(Sample::Float64(0));
        self.scratch.fill(0);
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Report {
    first: Progress,
    second: Option<Progress>,
    final_state: Progress,
    usage: Resources,
}

// The raw and control labels share the same conversion and reader calls.
fn window(src: &Input, reader: &mut Reader<'_>, dst: &mut Storage, path: Path, range: std::ops::Range<usize>, done: usize) -> Progress {
    let offset = (src.offset + range.start) as u64;
    let eof = range.end == src.frames * src.stride;
    let data = black_box(&src.file[src.offset + range.start..src.offset + range.end]);
    let mut refs = [&mut dst.left[done..], &mut dst.right[done..]];
    let planes = black_box(&mut refs[..src.channels]);
    match path {
        Path::Planar => reader.read_signed_planar(offset, data, eof, planes).unwrap().unwrap(),
        Path::Raw | Path::Control => {
            let slots = (src.frames - done) * src.channels;
            let raw = &mut dst.samples[..slots];
            let p = reader.read(offset, data, eof, raw).unwrap();
            let factor = 1.0_f32 / (1_u32 << (src.width - 1)) as f32;
            for (frame, words) in raw[..p.produced * src.channels].chunks_exact(src.channels).enumerate() {
                for (plane, word) in planes.iter_mut().zip(words) {
                    let Sample::Signed(x) = *word else { panic!("unexpected floating input") };
                    plane[frame] = x as f32 * factor;
                }
            }
            p
        }
    }
}

fn decode(src: &Input, layout: &Layout, dst: &mut Storage, path: Path, split: bool) -> Report {
    // Keep the frame scratch separate from the plane borrows.
    let mut scratch = [0; 8];
    let mut reader = Reader::new(layout, Padding::Warn, limits(), &mut scratch[..src.stride]).unwrap();
    let cut = src.first_bytes(split);
    let first = window(src, &mut reader, dst, path, 0..cut, 0);
    let second = if split { Some(window(src, &mut reader, dst, path, cut..src.frames * src.stride, first.produced)) } else { None };
    let final_state = reader.progress();
    let usage = reader.usage();
    dst.scratch = scratch;
    Report { first, second, final_state, usage }
}

fn execute(src: &Input, prepared: Option<&Layout>, dst: &mut Storage, path: Path, split: bool) -> Report {
    if let Some(layout) = prepared {
        decode(src, layout, dst, path, split)
    } else {
        let inspector = src.inspect_header();
        decode(src, inspector.layout().unwrap(), dst, path, split)
    }
}

fn verify(src: &Input, dst: &Storage, split: bool, r: &Report) {
    let cut = src.first_bytes(split);
    assert_eq!(r.first.consumed, cut);
    assert_eq!(r.first.produced, cut / src.stride);
    assert_eq!(r.first.next_frame as usize, cut / src.stride);
    assert!(r.first.warning.is_none());
    assert_eq!(r.second.is_some(), split);
    if let Some(second) = &r.second {
        let need = r.first.need.as_ref().unwrap();
        assert_eq!(need.offset, (src.offset + cut) as u64);
        assert_eq!(need.bytes, (src.stride - 1) as u64);
        assert_eq!(second.consumed, src.frames * src.stride - cut);
        assert_eq!(second.produced, src.frames - r.first.produced);
        assert_eq!(&r.final_state, second);
    } else {
        assert_eq!(r.final_state, r.first);
    }
    assert_eq!(r.final_state.next_frame as usize, src.frames);
    assert!(r.final_state.need.is_none() && r.final_state.warning.is_none());
    assert_eq!(r.usage.requests, 1 + u64::from(split));
    assert_eq!(r.usage.inspected, (src.frames * src.stride) as u64);
    assert_eq!(r.usage.work, r.usage.inspected + r.usage.requests);
    assert_eq!(r.usage.skipped, 0);
    for (f, pair) in src.expected.chunks_exact(src.channels).enumerate() {
        assert_eq!(dst.left[f].to_bits(), pair[0]);
        assert_eq!(dst.right[f].to_bits(), if src.channels == 2 { pair[1] } else { MARK });
    }
}

fn path_index(rotation: usize, trial: usize, position: usize) -> usize {
    const ORDERS: [[usize; 3]; 6] = [[0, 1, 2], [1, 2, 0], [2, 0, 1], [0, 2, 1], [2, 1, 0], [1, 0, 2]];
    let row = (rotation % ORDERS.len() + trial % ORDERS.len()) % ORDERS.len();
    ORDERS[row][position]
}

#[test]
fn every_rotation_balances_positions_and_predecessors() {
    assert_eq!(TRIALS, 6);
    for rotation in 0..TRIALS {
        let mut seen = [false; 27];
        let mut positions = [[0; 3]; 3];
        let mut pairs = [[0; 3]; 3];
        for trial in 0..TRIALS {
            let order = [0, 1, 2].map(|slot| path_index(rotation, trial, slot));
            let mut sorted = order;
            sorted.sort_unstable();
            assert_eq!(sorted, [0, 1, 2]);
            let key = 9 * order[0] + 3 * order[1] + order[2];
            assert!(!seen[key]);
            seen[key] = true;
            for (slot, path) in order.into_iter().enumerate() {
                positions[slot][path] += 1;
            }
            for pair in order.windows(2) {
                pairs[pair[0]][pair[1]] += 1;
            }
        }
        assert_eq!(positions, [[2; 3]; 3]);
        assert_eq!(pairs, [[0, 2, 2], [2, 0, 2], [2, 2, 0]]);
    }
}

#[test]
#[ignore = "full-size signed conversion checks without timing"]
fn full_size_planar_controls() {
    matrix(&[4096, 65536], 0);
}

fn compare(src: &Input, split: bool, fresh: bool, trials: usize, rotation: usize) {
    let inspector = src.inspect_header();
    let layout = inspector.layout().unwrap();
    assert_eq!(layout.frames as usize, src.frames);
    assert_eq!(layout.channels as usize, src.channels);
    assert_eq!(layout.stride as usize, src.stride);
    assert_eq!(layout.sound.as_ref().unwrap().audio.start, src.offset as u64);
    let prepared = (!fresh).then_some(layout);
    let mut dst = Storage::new(src);
    let paths = [Path::Raw, Path::Planar, Path::Control];
    dst.reset();
    let reference = execute(src, Some(layout), &mut dst, Path::Raw, split);
    verify(src, &dst, split, &reference);
    let scratch = dst.scratch;
    for path in paths {
        dst.reset();
        let report = execute(src, prepared, &mut dst, path, split);
        verify(src, &dst, split, &report);
        assert_eq!(report, reference);
        assert_eq!(dst.scratch, scratch);
    }
    for trial in 0..trials {
        for position in 0..paths.len() {
            let index = path_index(rotation, trial, position);
            let path = paths[index];
            dst.reset();
            let start = Instant::now();
            let report = black_box(execute(black_box(src), black_box(prepared), &mut dst, black_box(path), split));
            black_box((&dst.left[..], &dst.right[..]));
            let ns = start.elapsed().as_nanos();
            verify(src, &dst, split, &report);
            assert_eq!(report, reference);
            assert_eq!(dst.scratch, scratch);
            let order = if src.little { "le" } else { "be" };
            let inspection = if fresh { "fresh" } else { "prepared" };
            let delivery = if split { "split" } else { "contiguous" };
            println!(
                "planar28,{},{order},{},{},{delivery},{inspection},{},{},{},{},{},{},{ns}",
                src.width,
                src.channels,
                src.frames,
                trial + 1,
                position + 1,
                path.name(),
                report.usage.requests,
                report.usage.inspected,
                src.frames * src.channels
            );
        }
    }
}

fn matrix(sizes: &[usize], trials: usize) {
    let mut rotation = 0;
    for &frames in sizes {
        for width in [16, 24, 32] {
            for little in [false, true] {
                for channels in [1, 2] {
                    let src = Input::new(frames, channels, width, little);
                    for split in [false, true] {
                        for fresh in [false, true] {
                            compare(&src, split, fresh, trials, rotation);
                            rotation += 1;
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn small_planar_controls() {
    matrix(&[8, 17], 0);
}

#[test]
#[ignore = "resident signed conversion benchmark"]
fn timings() {
    println!("suite,bits,order,channels,frames,delivery,inspection,trial,position,path,requests,inspected,samples,elapsed_ns");
    matrix(&[4096, 65536], TRIALS);
}
