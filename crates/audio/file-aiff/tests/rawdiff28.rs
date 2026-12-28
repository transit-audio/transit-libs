//! Run this integration target alone with --nocapture. Compare lines
//! beginning RD28|, excluding the test runner's own timing and status.
#![forbid(unsafe_code)]

use std::io::{self, Write};
use transit_audio_file_aiff::*;

fn ample() -> Limits {
    let n = u64::MAX;
    Limits {
        extent: n,
        inspected: n,
        skipped: n,
        chunks: n,
        metadata_bytes: n,
        descriptors: n,
        requests: n,
        channels: n,
        frames: n,
        block_bytes: n,
        scratch: n,
        work: n,
    }
}

fn file(bits: u16, tag: Option<[u8; 4]>, data: &[u8]) -> Vec<u8> {
    let mut bytes = b"FORM".to_vec();
    let header = if tag.is_some() { 72 } else { 54 };
    bytes.extend((header + data.len() as u32 - 8).to_be_bytes());
    if tag.is_some() {
        bytes.extend(b"AIFCFVER");
        bytes.extend(4_u32.to_be_bytes());
        bytes.extend(0xa2805140_u32.to_be_bytes());
    } else {
        bytes.extend(b"AIFF");
    }
    bytes.extend(b"COMM");
    bytes.extend(if tag.is_some() { 24_u32 } else { 18_u32 }.to_be_bytes());
    bytes.extend(2_u16.to_be_bytes());
    bytes.extend(3_u32.to_be_bytes());
    bytes.extend(bits.to_be_bytes());
    bytes.extend([0x40, 0x0e, 0xbb, 0x80, 0, 0, 0, 0, 0, 0]);
    if let Some(t) = tag {
        bytes.extend(t);
        bytes.extend([0; 2]);
    }
    bytes.extend(b"SSND");
    bytes.extend((8 + data.len() as u32).to_be_bytes());
    bytes.extend([0; 8]);
    assert_eq!(bytes.len(), header as usize);
    bytes.extend(data);
    bytes.extend([0xa7; 16]);
    bytes
}

fn pcm(bits: u16, little: bool, dirty: bool) -> Vec<u8> {
    let size = usize::from(bits.div_ceil(8));
    let scale = 1_i64 << (bits - 1);
    let mut v = Vec::new();
    for (i, x) in [-scale, scale - 1, 0, -1, scale / 3, -(scale / 3)].into_iter().enumerate() {
        let mut word = (x as u32) << (size * 8 - bits as usize);
        if dirty && i == 5 {
            word |= 1;
        }
        if little {
            v.extend(&word.to_le_bytes()[..size]);
        } else {
            v.extend(&word.to_be_bytes()[4 - size..]);
        }
    }
    v
}

fn progress(w: &mut impl Write, p: &Progress) -> io::Result<()> {
    write!(w, "{},{},{}", p.consumed, p.produced, p.next_frame)?;
    if let Some(n) = &p.need {
        write!(w, ",n{}:{}", n.offset, n.bytes)?;
    }
    if let Some(l) = &p.warning {
        write!(w, ",w{}:{}", l.frame, l.channel)?;
    }
    Ok(())
}

fn state(w: &mut impl Write, r: &Reader<'_>) -> io::Result<()> {
    let u = r.usage();
    write!(w, "|p")?;
    progress(w, &r.progress())?;
    write!(
        w,
        "|u{},{},{},{},{},{},{},{},{},{},{},{}",
        u.extent,
        u.inspected,
        u.skipped,
        u.chunks,
        u.metadata_bytes,
        u.descriptors,
        u.requests,
        u.channels,
        u.frames,
        u.block_bytes,
        u.scratch,
        u.work
    )
}

fn read(w: &mut impl Write, r: &mut Reader<'_>, offset: u64, data: &[u8], eof: bool, slots: usize) -> io::Result<()> {
    const GUARD: Sample = Sample::Float64(0xdead_beef_aaaa_5555);
    let mut out = [GUARD; 10];
    let result = r.read(offset, data, eof, &mut out[..slots]);
    write!(w, "|r{offset},{},{},{}=", data.len(), u8::from(eof), slots)?;
    match result {
        Ok(p) => progress(w, &p)?,
        Err(e) => write!(w, "{e:?}")?,
    }
    state(w, r)?;
    write!(w, "|d")?;
    for s in out {
        match s {
            GUARD => write!(w, ".")?,
            Sample::Signed(x) => write!(w, "i{x};")?,
            Sample::Float32(x) => write!(w, "f{x:08x};")?,
            Sample::Float64(x) => write!(w, "d{x:016x};")?,
        }
    }
    Ok(())
}

struct Fixture<'a> {
    layout: &'a Layout,
    data: &'a [u8],
    base: u64,
    n: usize,
    mode: Padding,
}

impl Fixture<'_> {
    fn retry(&self, w: &mut impl Write, r: &mut Reader<'_>, slots: usize) -> io::Result<()> {
        let at = r.progress().need.map_or(self.base + self.n as u64, |n| n.offset);
        let index = usize::try_from(at - self.base).unwrap();
        read(w, r, at, &self.data[index..self.n], true, slots)
    }

    fn run(&self, w: &mut impl Write, cut: usize, kind: &str, limit: usize) -> io::Result<()> {
        let stride = self.n / 3;
        let mut policy = ample();
        let bound = limit as u64;
        match kind {
            "work" => policy.work = bound,
            "inspected" => policy.inspected = bound,
            "requests" => policy.requests = bound,
            "scratch" => policy.scratch = bound,
            "block" => policy.block_bytes = bound,
            "frames" => policy.frames = bound,
            "channels" => policy.channels = bound,
            "extent" => policy.extent = bound,
            "skipped" => policy.skipped = bound,
            _ => {}
        }
        let mut scratch = [0x5a; 16];
        write!(w, "RD28|{cut}|{kind}|{limit}")?;
        {
            let size = if kind == "capacity" { limit } else { stride };
            match Reader::new(self.layout, self.mode, policy, &mut scratch[..size]) {
                Err(e) => write!(w, "|new={e:?}")?,
                Ok(mut r) => {
                    let base = self.base;
                    let data = self.data;
                    let n = self.n;
                    match kind {
                        "eof" => read(w, &mut r, base, &data[..cut], true, 8)?,
                        "slots" => read(w, &mut r, base, data, true, limit)?,
                        "skipped" => {
                            read(w, &mut r, base, &data[..cut], false, 6)?;
                            for frame in [2, 0, 4, 1] {
                                write!(w, "|s{frame}={:?}", r.seek(frame))?;
                                state(w, &r)?;
                            }
                        }
                        "wrong" => {
                            read(w, &mut r, base, &data[..cut], false, 6)?;
                            read(w, &mut r, base + cut as u64 + 1, &data[cut..n], false, 6)?;
                            read(w, &mut r, u64::MAX, &[], true, 0)?;
                        }
                        _ => {
                            if cut > 0 || kind == "split" {
                                read(w, &mut r, base, &data[..cut], false, 6)?;
                            }
                            self.retry(w, &mut r, 6)?;
                        }
                    }
                    self.retry(w, &mut r, 2)?;
                    self.retry(w, &mut r, 8)?;
                }
            }
        }
        write!(w, "|x")?;
        for x in scratch {
            write!(w, "{x:02x}")?;
        }
        writeln!(w)
    }

    fn matrix(&self, w: &mut impl Write) -> io::Result<()> {
        let n = self.n;
        let stride = n / 3;
        for cut in 0..=n {
            for kind in ["split", "wrong", "eof"] {
                self.run(w, cut, kind, 0)?;
            }
            // Charge boundaries for each fragment, including a partial
            // first call and the remainder of its last incomplete frame.
            for end in [stride, 2 * stride, n, cut] {
                if end == 0 || end == cut && cut.is_multiple_of(stride) && end != n {
                    // A repeated boundary is harmless. Keep aligned ends.
                    if end == 0 {
                        continue;
                    }
                }
                let calls = if cut > 0 && end > cut { 2 } else { 1 };
                for (kind, edge) in [("work", end + calls), ("inspected", end)] {
                    self.run(w, cut, kind, edge - 1)?;
                    self.run(w, cut, kind, edge)?;
                }
            }
        }
        for cut in [0, 1, stride + 1, 2 * stride - 1] {
            for kind in ["inspected", "work", "block"] {
                for budget in 0..=n + 4 {
                    self.run(w, cut, kind, budget)?;
                }
            }
            for budget in 0..=4 {
                self.run(w, cut, "requests", budget)?;
                self.run(w, cut, "frames", budget)?;
            }
        }
        for slots in 0..=10 {
            self.run(w, 0, "slots", slots)?;
        }
        for budget in 0..=stride {
            self.run(w, 0, "scratch", budget)?;
            self.run(w, 0, "capacity", budget)?;
        }
        for budget in 0..=3 {
            self.run(w, 0, "channels", budget)?;
        }
        for budget in 0..=self.base as usize + n + 1 {
            self.run(w, 0, "extent", budget)?;
        }
        for budget in 0..=5 * stride {
            self.run(w, stride + 1, "skipped", budget)?;
        }
        Ok(())
    }
}

fn trace(w: &mut impl Write, bits: u16, tag: Option<[u8; 4]>, payload: &[u8]) -> io::Result<()> {
    let bytes = file(bits, tag, payload);
    let mut inspector = Inspector::new(SizeMode::Strict, ample(), Some(bytes.len() as u64), None);
    for _ in 0..bytes.len() {
        if inspector.layout().is_some() {
            break;
        }
        let offset = inspector.need().unwrap().offset;
        inspector.feed(offset, &bytes[offset as usize..], false).unwrap();
    }
    let layout = inspector.layout().unwrap();
    let base = layout.sound.as_ref().unwrap().audio.start;
    for mode in [Padding::Warn, Padding::Reject] {
        writeln!(w, "RD28|case|{bits}|{tag:?}|{mode:?}|{payload:02x?}|base={base}")?;
        Fixture { layout, data: &bytes[base as usize..], base, n: payload.len(), mode }.matrix(w)?;
    }
    Ok(())
}

#[test]
#[ignore = "differential trace, run with raw_compare.py"]
fn rawdiff28() -> io::Result<()> {
    let mut w = io::BufWriter::new(io::stdout().lock());
    writeln!(w)?;
    for bits in 1_u16..=32 {
        for tag in [None, Some(*b"sowt")] {
            let little = tag.is_some();
            trace(&mut w, bits, tag, &pcm(bits, little, false))?;
            if !bits.is_multiple_of(8) {
                trace(&mut w, bits, tag, &pcm(bits, little, true))?;
            }
        }
    }
    for (bits, tag) in [(16, *b"NONE"), (12, *b"twos"), (24, *b"in24"), (32, *b"in32")] {
        trace(&mut w, bits, Some(tag), &pcm(bits, false, false))?;
    }
    let single = [0x80000000_u32, 1, 0x7f800000, 0xff800000, 0x7fc12345, 0xff800123];
    let double = [0x8000000000000000_u64, 1, 0x7ff0000000000000, 0xfff0000000000000, 0x7ff800000000cafe, 0xfff0000000000123];
    for tag in [*b"fl32", *b"FL32"] {
        trace(&mut w, 32, Some(tag), &single.map(u32::to_be_bytes).concat())?;
    }
    for tag in [*b"fl64", *b"FL64"] {
        trace(&mut w, 64, Some(tag), &double.map(u64::to_be_bytes).concat())?;
    }
    raw_more(&mut w)?;
    w.flush()
}

fn raw_more(w: &mut impl Write) -> io::Result<()> {
    for bits in 1_u16..=32 {
        for channels in [1_usize, 6] {
            for little in [false, true] {
                raw_more_case(w, bits, channels, little, false)?;
                if !bits.is_multiple_of(8) {
                    raw_more_case(w, bits, channels, little, true)?;
                }
            }
        }
    }
    Ok(())
}

fn raw_more_case(w: &mut impl Write, bits: u16, channels: usize, little: bool, dirty: bool) -> io::Result<()> {
    let size = usize::from(bits.div_ceil(8));
    let stride = size * channels;
    let scale = 1_i64 << (bits - 1);
    let pattern = [-scale, scale - 1, 0, -1, scale / 3, -(scale / 3)];
    let mut payload = Vec::new();
    let mut expected = Vec::new();
    for frame in 0..4 {
        for channel in 0..channels {
            let x = pattern[(frame + channel) % pattern.len()] as i32;
            expected.push(Sample::Signed(x));
            let mut word = (x as u32) << (size * 8 - usize::from(bits));
            if dirty && frame == 3 && channel == 0 {
                word |= 1;
            }
            if little {
                payload.extend_from_slice(&word.to_le_bytes()[..size]);
            } else {
                payload.extend_from_slice(&word.to_be_bytes()[4 - size..]);
            }
        }
    }
    let mut bytes = file(bits, little.then_some(*b"sowt"), &payload);
    let common = if little { 32 } else { 20 };
    bytes[common..common + 2].copy_from_slice(&(channels as u16).to_be_bytes());
    bytes[common + 2..common + 6].copy_from_slice(&4_u32.to_be_bytes());
    let mut inspector = Inspector::new(SizeMode::Strict, ample(), Some(bytes.len() as u64), None);
    for _ in 0..bytes.len() {
        if inspector.layout().is_some() {
            break;
        }
        let offset = inspector.need().unwrap().offset;
        inspector.feed(offset, &bytes[offset as usize..], false).unwrap();
    }
    let layout = inspector.layout().unwrap();
    assert_eq!((layout.frames, layout.channels as usize, layout.stride as usize), (4, channels, stride));
    let base = layout.sound.as_ref().unwrap().audio.start;
    for mode in [Padding::Warn, Padding::Reject] {
        for cut in 0..=payload.len() {
            write!(w, "RD28|more|{bits}|{channels}|le={little}|dirty={dirty}|{mode:?}|{cut}")?;
            let mut scratch = [0x5a; 24];
            let mut done = 0;
            let mut rejected = false;
            let mut warned = false;
            {
                let mut r = Reader::new(layout, mode, ample(), &mut scratch[..stride]).unwrap();
                for (start, end, eof) in [(0, cut, false), (cut, payload.len(), true)] {
                    const GUARD: Sample = Sample::Float64(0xdead_beef_aaaa_5555);
                    let mut out = [GUARD; 30];
                    let result = r.read(base + start as u64, &payload[start..end], eof, &mut out[..5 * channels]);
                    write!(w, "|r{start}:{end}={result:?}")?;
                    state(w, &r)?;
                    write!(w, "|d{out:?}")?;
                    let p = r.progress();
                    let strict = dirty && matches!(mode, Padding::Reject) && end == payload.len();
                    let next = if strict { 3 } else { end / stride };
                    assert_eq!((p.produced, p.next_frame as usize), (next - done, next));
                    let count = (next - done) * channels;
                    assert_eq!(&out[..count], &expected[done * channels..next * channels]);
                    assert!(out[count..].iter().all(|&x| x == GUARD));
                    done = next;
                    if strict {
                        assert!(matches!(result, Err(ReadError::Noncanonical(Location { frame: 3, channel: 0 }))));
                        rejected = true;
                        break;
                    }
                    let ok = result.unwrap();
                    assert_eq!(ok.consumed, end - start);
                    assert_eq!(ok.produced, p.produced);
                    if let Some(location) = ok.warning {
                        assert_eq!((location.frame, location.channel), (3, 0));
                        warned = true;
                    }
                }
            }
            assert_eq!(rejected, dirty && matches!(mode, Padding::Reject));
            assert_eq!(warned, dirty && matches!(mode, Padding::Warn));
            assert_eq!(done, if rejected { 3 } else { 4 });
            writeln!(w, "|x{scratch:02x?}")?;
        }
    }
    Ok(())
}
