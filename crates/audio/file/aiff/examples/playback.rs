//! Run with cargo run --release --example playback -- 1
//! Add costs after the pass count for the aligned conversion measurements.
//! Both modes emit CSV and use a resident 257-frame repeating signal.
//! Playback times the reader and precomputed range dispatch. Costs measures
//! the reader, planar conversion, both together and a benchmark-only reference.
//! Word and position checks run outside timed sections.
#![forbid(unsafe_code)]

use std::hint::black_box;
use std::mem::size_of_val;
use std::time::Instant;
use transit_audio_file_aiff::{Inspector, Layout, Limits, Padding, Reader, Sample, SizeMode};
use transit_audio_file_aiff::{Revision, Window};

const PERIOD: usize = 257;
const REFILL: usize = 65_536;
const CAP: usize = 1_048_576;

fn limits() -> Limits {
    Limits {
        extent: 1 << 32,
        inspected: 1 << 32,
        skipped: 1 << 33,
        chunks: 8,
        metadata_bytes: 1024,
        descriptors: 8,
        requests: 8192,
        channels: 64,
        frames: u32::MAX.into(),
        block_bytes: 4 * CAP as u64,
        scratch: 1024,
        work: 1 << 40,
    }
}

struct Source {
    channels: usize,
    width: usize,
    header: Vec<u8>,
    bytes: Vec<u8>,
    end: u64,
    far: u32,
}

impl Source {
    fn new(channels: usize, width: usize) -> Self {
        let stride = channels * width;
        let far = (1_u32 << 31) / stride as u32 + 1;
        let frames = (far + 2 * REFILL as u32).next_multiple_of(2);
        let payload = frames * stride as u32;
        let float = width == 4;
        let start = if float { 72 } else { 54 };
        let mut h = b"FORM".to_vec();
        h.extend((payload + start - 8).to_be_bytes());
        if float {
            h.extend(b"AIFCFVER");
            h.extend(4_u32.to_be_bytes());
            h.extend(0xa2805140_u32.to_be_bytes());
        } else {
            h.extend(b"AIFF");
        }
        h.extend(b"COMM");
        h.extend(if float { 24_u32 } else { 18_u32 }.to_be_bytes());
        h.extend((channels as u16).to_be_bytes());
        h.extend(frames.to_be_bytes());
        h.extend(((width * 8) as u16).to_be_bytes());
        h.extend([0x40, 0x0e, 0xbb, 0x80, 0, 0, 0, 0, 0, 0]);
        if float {
            h.extend(b"fl32\0\0");
        }
        h.extend(b"SSND");
        h.extend((payload + 8).to_be_bytes());
        h.extend([0; 8]);
        assert_eq!(h.len(), start as usize);
        let mut bytes = Vec::with_capacity((PERIOD + REFILL.min(CAP / channels)) * stride);
        for i in 0..bytes.capacity().min((PERIOD + REFILL.min(CAP / channels)) * stride) / width {
            let index = (i % (channels * PERIOD)) as u32;
            if float {
                let word = [0x80000000_u32, 1, 0x7fc12345, 0xff800000].get(index as usize).copied().unwrap_or(0x40000000 + index);
                bytes.extend(word.to_be_bytes());
            } else {
                let raw = (index * 997) ^ 0x800000;
                bytes.extend(&raw.to_be_bytes()[1..]);
            }
        }
        Self { channels, width, header: h, bytes, end: u64::from(start + payload), far }
    }

    fn expected(&self, frame: usize, channel: usize) -> Sample {
        let k = ((frame % PERIOD) * self.channels + channel) as u32;
        if self.width == 3 {
            Sample::Signed(((k * 997) & 0xffffff) as i32 - 8_388_608)
        } else {
            Sample::Float32(match k {
                0 => 0x80000000,
                1 => 1,
                2 => 0x7fc12345,
                3 => 0xff800000,
                _ => 0x40000000 + k,
            })
        }
    }
}

struct Request<'a> {
    frame: u32,
    offset: u64,
    data: &'a [u8],
    samples: usize,
}

struct Plan<'a> {
    name: &'static str,
    seek: bool,
    refill: usize,
    requests: Vec<Request<'a>>,
}

impl<'a> Plan<'a> {
    fn new(src: &'a Source, name: &'static str, seek: bool, refill: usize, starts: impl IntoIterator<Item = u32>) -> Self {
        let step = CAP / src.channels;
        let stride = src.channels * src.width;
        let mut requests = Vec::new();
        for start in starts {
            for delta in (0..refill).step_by(step) {
                let frame = start + delta as u32;
                let count = step.min(refill - delta);
                let i = (frame as usize % PERIOD) * stride;
                let offset = src.header.len() as u64 + u64::from(frame) * stride as u64;
                assert!(offset + (count * stride) as u64 <= src.end);
                requests.push(Request { frame, offset, data: &src.bytes[i..i + count * stride], samples: count * src.channels });
            }
        }
        Self { name, seek, refill, requests }
    }

    fn run(&self, src: &Source, layout: &Layout, repeats: usize) {
        let stride = src.channels * src.width;
        let mut scratch = vec![0; stride];
        let capacity = self.requests.iter().map(|q| q.samples).max().unwrap();
        let mut out = vec![Sample::Signed(0); capacity];
        let total: usize = self.requests.iter().map(|q| q.samples).sum();
        let reads = self.requests.len();
        let seeks = if self.seek { reads } else { 0 };
        let format = if src.width == 3 { "aiff24" } else { "fl32" };
        let mut check = Reader::new(layout, Revision(1), Padding::Warn, limits(), &mut scratch).unwrap();
        for q in &self.requests {
            if self.seek {
                let pos = check.seek(Revision(1), q.frame).unwrap();
                assert_eq!(pos.next_frame, q.frame);
                if let Some(n) = pos.need {
                    assert_eq!(n.offset, q.offset);
                }
            }
            assert_eq!(check.progress().next_frame, q.frame);
            let dst = &mut out[..q.samples];
            let p = check.read(Window { revision: Revision(1), at: q.offset, bytes: q.data }, false, dst).unwrap();
            assert_eq!(p.consumed, q.data.len());
            assert_eq!(p.produced_frames, q.samples / src.channels);
            assert_eq!(p.next_frame, q.frame + p.produced_frames as u32);
            assert!(p.warning.is_none());
            if let Some(n) = p.need {
                assert_eq!(n.offset, q.offset + p.consumed as u64);
            }
            for (i, word) in dst.iter().enumerate() {
                assert_eq!(*word, src.expected(q.frame as usize + i / src.channels, i % src.channels));
            }
        }

        for pass in 1..=repeats {
            let mut r = Reader::new(layout, Revision(1), Padding::Warn, limits(), &mut scratch).unwrap();
            let start = Instant::now();
            for q in &self.requests {
                if self.seek {
                    black_box(r.seek(Revision(1), q.frame).unwrap());
                }
                let dst = &mut out[..q.samples];
                black_box(r.read(Window { revision: Revision(1), at: q.offset, bytes: q.data }, false, dst).unwrap());
                black_box(&*dst);
            }
            let ns = start.elapsed().as_nanos();
            let usage = r.usage();
            println!(
                "{format},{},{},{pass},{},{reads},{seeks},{},{total},{},{},{},{},{},{},{},{ns}",
                src.channels,
                self.name,
                self.refill,
                usage.requests,
                total * src.width,
                src.header.len(),
                src.bytes.len(),
                size_of_val(out.as_slice()),
                scratch.len(),
                usage.scratch,
                size_of_val(self.requests.as_slice())
            );
        }
    }
}

fn planar_f32(words: &[Sample], dst: &mut [f32], channels: usize) {
    for (frame, src) in words.chunks_exact(channels).enumerate() {
        for (channel, word) in src.iter().enumerate() {
            dst[channel * REFILL + frame] = match *word {
                Sample::Signed(value) => value as f32 * (1.0 / 8_388_608.0),
                Sample::Float32(bits) => f32::from_bits(bits),
                Sample::Float64(_) => unreachable!(),
            };
        }
    }
}

// Throughput reference only. Assumes prevalidated, canonical full frames.
// Omits all location, policy, incremental input and error handling.
fn direct_reference(data: &[u8], width: usize, out: &mut [Sample]) {
    if width == 3 {
        for (word, b) in out.iter_mut().zip(data.as_chunks::<3>().0) {
            *word = Sample::Signed(i32::from_be_bytes([b[0], b[1], b[2], 0]) >> 8);
        }
    } else {
        for (word, b) in out.iter_mut().zip(data.as_chunks::<4>().0) {
            *word = Sample::Float32(u32::from_be_bytes(*b));
        }
    }
}

fn validate_block(src: &Source, q: &Request<'_>, words: &[Sample], planes: &[f32]) {
    for channel in 0..src.channels {
        for frame in 0..REFILL {
            let exact = src.expected(q.frame as usize + frame, channel);
            assert_eq!(words[frame * src.channels + channel], exact);
            let bits = match exact {
                Sample::Signed(code) => ((f64::from(code) / 8_388_608.0) as f32).to_bits(),
                Sample::Float32(bits) => bits,
                Sample::Float64(_) => unreachable!(),
            };
            assert_eq!(planes[channel * REFILL + frame].to_bits(), bits);
        }
    }
}

fn measure_costs(src: &Source, layout: &Layout, repeats: usize) {
    const BLOCKS: usize = 8;
    let plan = Plan::new(src, "contiguous", false, REFILL, (0..BLOCKS).map(|i| (i * REFILL) as u32));
    assert_eq!(plan.requests.len(), BLOCKS);
    assert_eq!(plan.refill, REFILL);
    assert!(!plan.seek);
    let channels = src.channels;
    let n = channels * REFILL;
    let mut scratch = vec![0; channels * src.width];
    let mut words = vec![Sample::Signed(0); n];
    let mut planes = vec![0_f32; n];
    // Keep the actual reader output for conversion-only passes.
    let mut saved = vec![Sample::Signed(0); BLOCKS * n];
    let mut check = Reader::new(layout, Revision(1), Padding::Warn, limits(), &mut scratch).unwrap();
    for (q, block) in plan.requests.iter().zip(saved.chunks_exact_mut(n)) {
        assert_eq!(q.samples, n);
        assert_eq!(q.data.len(), n * src.width);
        let p = check.read(Window { revision: Revision(1), at: q.offset, bytes: q.data }, false, block).unwrap();
        assert_eq!(p.consumed, q.data.len());
        assert_eq!(p.produced_frames, REFILL);
        assert_eq!(p.next_frame, q.frame + REFILL as u32);
        assert!(p.warning.is_none());
        planar_f32(block, &mut planes, channels);
        validate_block(src, q, block, &planes);
        direct_reference(q.data, src.width, &mut words);
        assert_eq!(words.as_slice(), &*block);
    }
    let format = if src.width == 3 { "aiff24" } else { "fl32" };
    let cases = ["reader", "sample_to_planar", "reader_and_planar", "direct_reference_only"];
    for pass in 1..=repeats {
        for slot in 0..cases.len() {
            let case = cases[(slot + (pass - 1) % cases.len()) % cases.len()];
            let mut reader = Reader::new(layout, Revision(1), Padding::Warn, limits(), &mut scratch).unwrap();
            let start = Instant::now();
            match case {
                "reader" => {
                    for q in &plan.requests {
                        black_box(
                            reader
                                .read(Window { revision: Revision(1), at: black_box(q.offset), bytes: black_box(q.data) }, false, &mut words)
                                .unwrap(),
                        );
                        black_box(words.as_slice());
                    }
                }
                "sample_to_planar" => {
                    for block in saved.chunks_exact(n) {
                        planar_f32(black_box(block), &mut planes, channels);
                        black_box(planes.as_slice());
                    }
                }
                "reader_and_planar" => {
                    for q in &plan.requests {
                        black_box(
                            reader
                                .read(Window { revision: Revision(1), at: black_box(q.offset), bytes: black_box(q.data) }, false, &mut words)
                                .unwrap(),
                        );
                        planar_f32(black_box(words.as_slice()), &mut planes, channels);
                        black_box(planes.as_slice());
                    }
                }
                "direct_reference_only" => {
                    for q in &plan.requests {
                        direct_reference(black_box(q.data), src.width, &mut words);
                        black_box(words.as_slice());
                    }
                }
                _ => unreachable!(),
            }
            let ns = start.elapsed().as_nanos();
            let last = plan.requests.last().unwrap();
            match case {
                "reader" | "direct_reference_only" => assert_eq!(words.as_slice(), &saved[(BLOCKS - 1) * n..]),
                "sample_to_planar" => validate_block(src, last, &saved[(BLOCKS - 1) * n..], &planes),
                "reader_and_planar" => validate_block(src, last, &words, &planes),
                _ => unreachable!(),
            }
            if case.starts_with("reader") {
                assert_eq!(reader.progress().next_frame, (BLOCKS * REFILL) as u32);
            }
            println!(
                "{format},{channels},{},{case},{pass},{BLOCKS},{REFILL},{},{},{},{},{ns}",
                plan.name,
                n * BLOCKS,
                n * src.width,
                size_of_val(words.as_slice()),
                size_of_val(planes.as_slice())
            );
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let repeats = args.next().map_or(1, |s| s.parse::<usize>().unwrap());
    assert!(repeats > 0);
    let mode = args.next();
    let channels_list: &[usize] = match mode.as_deref() {
        None => {
            println!(
                "format,channels,case,pass,refill_frames,reads,seeks,usage_requests,samples,input_bytes,header_bytes,resident_payload_bytes,output_bytes,scratch_bytes,peak_scratch_bytes,plan_bytes,elapsed_ns"
            );
            &[1, 2, 16, 64]
        }
        Some("costs") => {
            println!(
                "format,channels,pattern,case,pass,blocks,frames_per_block,total_samples,encoded_bytes_per_block,sample_bytes_per_block,planar_bytes_per_block,elapsed_ns"
            );
            &[2, 16]
        }
        Some(other) => panic!("unknown mode {other}"),
    };
    for width in [3, 4] {
        for &channels in channels_list {
            let src = Source::new(channels, width);
            let mut inspector = Inspector::new(Revision(1), SizeMode::Unsigned, limits(), Some(src.end), None);
            for _ in 0..=src.header.len() {
                if inspector.layout().is_some() {
                    break;
                }
                let need = inspector.need().expect("missing structural request");
                assert!(need.bytes > 0);
                let at = usize::try_from(need.offset).unwrap();
                let byte = src.header.get(at..at + 1).expect("requested sample body");
                inspector.feed(Window { revision: Revision(1), at: need.offset, bytes: byte }, false).unwrap();
            }
            let layout = inspector.layout().expect("header requests did not converge");
            let stride = (channels * width) as u64;
            let start = if width == 3 { 54_u64 } else { 72_u64 };
            let frames = (src.end - start) / stride;
            assert_eq!(u64::from(layout.frames), frames);
            assert_eq!(u64::from(layout.stride), stride);
            assert_eq!(layout.form_end, src.end);
            assert!(layout.unsigned_required);
            assert_eq!(layout.sound.as_ref().unwrap().audio, start..start + frames * stride);
            assert!(u64::from(src.far) * stride > 1 << 31);
            if mode.as_deref() == Some("costs") {
                measure_costs(&src, layout, repeats);
                continue;
            }
            let refill = REFILL.min(CAP / channels);
            let count = 8 * REFILL / refill;
            let step = refill as u32 - 4;
            // Revisit an earlier region, locate beyond 2 GiB, then loop home.
            let jumps = (0..count).map(|i| match i {
                j if j == count - 1 => 0,
                j if j >= count - 3 => src.far + (j - (count - 3)) as u32 * step,
                j if j >= count / 2 => (j - count / 2 + 1) as u32 * step,
                j => j as u32 * step,
            });
            let plans = [
                Plan::new(&src, "playback_seek", true, refill, jumps),
                Plan::new(&src, "playback_seq", false, refill, (0..count).map(|i| (i * refill) as u32)),
                Plan::new(&src, "forward", true, 2048, (1..=240).map(|i| i * 2048)),
                Plan::new(&src, "audition", false, 4096, (0..16).map(|i| i * 4096)),
            ];
            for plan in plans {
                plan.run(&src, layout, repeats);
            }
        }
    }
}
