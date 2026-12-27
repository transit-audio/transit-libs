#[allow(dead_code)]
mod oracle;
use oracle as o;
use std::num::NonZeroU32;
use transit_audio_file_aiff::*;

fn limits() -> Limits {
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

fn walk(p: &mut Inspector<'_>, v: &[u8], cut: usize) -> Result<(), Error> {
    for _ in 0..=v.len() + 1 {
        if p.layout().is_some() {
            return Ok(());
        }
        let need = p.need().expect("incomplete without a request");
        assert!(need.bytes > 0);
        let start = usize::try_from(need.offset).unwrap();
        let stop = if start < cut { cut } else { v.len() };
        assert!(start <= stop);
        let r = p.feed(need.offset, &v[start..stop], stop == v.len())?;
        assert!(r.consumed <= stop - start);
        if let Some(next) = r.need {
            assert!(next.offset > need.offset);
        }
    }
    panic!("inspection did not terminate");
}
fn inspect(v: &[u8]) -> Result<Inspector<'static>, Error> {
    let mut p = Inspector::new(SizeMode::Strict, limits(), None, None);
    walk(&mut p, v, v.len())?;
    Ok(p)
}

#[test]
fn order_extent_and_prefixes() {
    let v = o::reordered();
    for cut in 0..=v.len() {
        let mut log = [[0; 4]; 3];
        let mut p = Inspector::new(SizeMode::Strict, limits(), None, Some(&mut log));
        walk(&mut p, &v, cut).unwrap();
        let l = p.layout().unwrap();
        assert_eq!((l.form_end, l.frames, l.channels, l.stride), (94, 2, 1, 3));
        assert!(l.sound_before_common);
        assert_eq!(l.indices(), 0..1);
        assert_eq!(l.duration().0, 2);
        assert_eq!(l.duration().1.hz(), Ok(48000));
        let s = l.sound.as_ref().unwrap();
        assert_eq!(s.offset_bytes, 28..30);
        assert_eq!(s.audio, 30..36);
        assert_eq!(s.slack, 36..38);
        assert_eq!(s.block_size, 8);
        assert_eq!(p.omitted().unwrap(), &[*b"ANNO", *b"NAME", *b"ANNO"]);
    }
    for end in 0..94 {
        let mut p = Inspector::new(SizeMode::Strict, limits(), None, None);
        let r = p.feed(0, &v[..end], false).unwrap();
        assert!(p.layout().is_none() && r.need.is_some());
        assert!(matches!(inspect(&v[..end]), Err(Error::Truncated(_))));
    }
    for v in o::valid_empty() {
        let p = inspect(&v).unwrap();
        assert_eq!(p.layout().unwrap().frames, 0);
    }
}

#[test]
fn malformed_and_rates() {
    for (v, issue, _) in o::invalid() {
        match issue {
            o::Issue::Encoding(t) => {
                assert!(matches!(inspect(&v),Err(Error::UnsupportedEncoding(x)) if x==t))
            }
            o::Issue::Version(t) => {
                assert!(matches!(inspect(&v),Err(Error::UnsupportedVersion(x)) if x==t))
            }
            _ => assert!(matches!(inspect(&v), Err(Error::Malformed { .. })), "{issue:?}"),
        }
    }
    for &(e, m, r) in o::RATES {
        let v = o::rate_file(e, m);
        let result = inspect(&v);
        use o::Rate as R;
        let expected = match r {
            R::Hz(h) => Ok(h),
            R::Fraction => Err(HzError::Fractional),
            R::Overflow => Err(HzError::Overflow),
            R::PositiveSubnormal => {
                assert!(matches!(result, Err(Error::SubnormalRate)));
                continue;
            }
            _ => {
                assert!(matches!(result, Err(Error::Malformed { field: Field::Rate, .. })));
                continue;
            }
        };
        let p = result.unwrap();
        let rate = p.layout().unwrap().rate;
        assert_eq!(rate.hz(), expected);
        assert_eq!(rate.parts(), (m, i32::from(e) - 16446));
        assert_eq!(rate.bytes(), v[28..38]);
    }
}

fn read_cases(l: &Layout, v: &[u8], expected: &[Sample], dirty: bool) {
    let range = &l.sound.as_ref().unwrap().audio;
    let data = &v[range.start as usize..range.end as usize];
    let ch = usize::from(l.channels);
    let stride = l.stride as usize;
    let frames = l.frames as usize;
    for (cut, capacity) in o::splits(data.len(), frames) {
        let mut scratch = [0; 64];
        let mut r = Reader::new(l, Padding::Warn, limits(), &mut scratch).unwrap();
        let mut out = vec![Sample::Signed(77); expected.len()];
        let mut at = 0;
        let mut done = 0;
        let mut warned = false;
        for _ in 0..=data.len() + frames {
            if done == frames {
                break;
            }
            let end = if at < cut { cut } else { data.len() };
            let dest = if done < capacity { capacity } else { frames };
            let p = r.read(range.start + at as u64, &data[at..end], end == data.len(), &mut out[done * ch..dest * ch]).unwrap();
            assert!(p.consumed > 0 || p.produced > 0);
            at += p.consumed;
            done += p.produced;
            assert!(at <= end && done <= dest);
            assert_eq!(done, p.next_frame as usize);
            assert_eq!(done, at / stride);
            if let Some(w) = p.warning {
                assert_eq!((w.frame, w.channel), (1, 1));
                warned = true;
            }
        }
        assert_eq!((at, done, warned), (data.len(), frames, dirty));
        assert_eq!(out, expected);
    }
    let mut scratch = [0; 64];
    let mut r = Reader::new(l, Padding::Reject, limits(), &mut scratch).unwrap();
    for i in (0..frames).rev() {
        r.seek(i as u32).unwrap();
        let mut out = vec![Sample::Signed(77); ch];
        let result = r.read(range.start + (i * stride) as u64, &data[i * stride..], true, &mut out);
        if dirty && i == 1 {
            assert!(matches!(result, Err(ReadError::Noncanonical(Location { frame: 1, channel: 1 }))));
            assert_eq!(r.progress().next_frame, 1);
            assert_eq!(out, vec![Sample::Signed(77); ch]);
            break;
        }
        assert_eq!(result.unwrap().produced, 1);
        assert_eq!(out, &expected[i * ch..(i + 1) * ch]);
    }
}

#[test]
fn words_splits_and_seeks() {
    for x in o::integers() {
        let p = inspect(&x.file).unwrap();
        let l = p.layout().unwrap();
        assert_eq!(l.code, x.code);
        assert_eq!(l.version, x.code.map(|_| o::VERSION));
        assert_eq!(l.indices(), 0..3);
        assert_eq!(l.precision, u8::try_from(x.bits).unwrap());
        assert_eq!(l.stride as usize, x.stride);
        assert_eq!(l.encoding, if x.code == Some(*b"sowt") { Encoding::SignedLittle } else { Encoding::SignedBig });
        read_cases(l, &x.file, &x.samples.map(Sample::Signed), x.first_warning.is_some());
    }
    for (code, v) in o::floats() {
        let p = inspect(&v).unwrap();
        let l = p.layout().unwrap();
        assert_eq!(l.code, Some(code));
        if code[2] == b'3' { read_cases(l, &v, &o::F32.map(Sample::Float32), false) } else { read_cases(l, &v, &o::F64.map(Sample::Float64), false) }
    }
}

#[test]
fn sparse_ranges() {
    for x in [o::annotation(), o::sparse_sound(false), o::sparse_sound(true)] {
        if x.extension {
            let mut p = Inspector::new(SizeMode::Strict, limits(), Some(x.end), None);
            assert!(matches!(p.feed(0, &x.parts[0].1, false), Err(Error::UnsignedRequired { offset: 4 })));
        }
        let mut p = Inspector::new(SizeMode::Unsigned, limits(), Some(x.end), None);
        for _ in 0..100 {
            if p.layout().is_some() {
                break;
            }
            let n = p.need().unwrap();
            let bytes = x.request(n.offset, 1).expect("access to a hole");
            p.feed(n.offset, bytes, false).unwrap();
        }
        let l = p.layout().unwrap();
        assert_eq!((l.frames, l.form_end, l.unsigned_required), (x.frames, x.end, x.extension));
        if x.frames != 0 {
            assert_eq!(l.sound.as_ref().unwrap().audio, x.audio);
        }
        assert!(p.usage().inspected <= 54);
        assert!(p.usage().skipped >= 0x7ffff000);
    }
}

#[derive(Default)]
struct Destination {
    bytes: Vec<u8>,
    trace: Vec<Option<usize>>,
    fault: Option<(usize, Option<usize>)>,
}
impl Sink for Destination {
    type Failure = ();
    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, ()> {
        let call = self.trace.len();
        self.trace.push(Some(bytes.len()));
        let count = match self.fault {
            Some((i, n)) if i == call => n.ok_or(())?,
            _ => bytes.len(),
        };
        let start = usize::try_from(offset).unwrap();
        let end = start + count;
        assert!(end <= 4096);
        self.bytes.resize(end.max(self.bytes.len()), 0);
        self.bytes[start..end].copy_from_slice(&bytes[..count]);
        Ok(count)
    }
}
fn writer(s: Destination, f: Format, mode: SizeMode, policy: Limits) -> Writer<Destination> {
    Writer::new(s, f, 1, NonZeroU32::new(48000).unwrap(), mode, policy)
}

#[test]
fn fresh_and_faults() {
    for (bits, expected) in o::exports() {
        let format = match bits {
            16 => Format::Aiff16,
            24 => Format::Aiff24,
            _ => Format::Aiff32,
        };
        let lo = i32::MIN >> (32 - bits);
        let samples = [lo, -1, !lo].map(Sample::Signed);
        let mut scratch = [0; 16];
        let mut w = writer(Destination::default(), format, SizeMode::Strict, limits());
        w.begin().unwrap();
        if bits < 32 {
            for bad in [lo - 1, -lo] {
                assert!(matches!(w.append(1, 2, &[samples[0], Sample::Signed(bad)], &mut scratch), Err(WriteError::OutOfWidth(_))));
                assert_eq!(w.accepted(), 0);
            }
        }
        assert!(w.append(1, 3, &samples[..2], &mut scratch).is_err());
        assert!(w.append(2, 1, &samples[..2], &mut scratch).is_err());
        assert!(w.append(1, 3, &samples, &mut []).is_err());
        assert_eq!(w.accepted(), 0);
        w.append(1, 3, &samples, &mut scratch).unwrap();
        let size = w.finish().unwrap();
        assert_eq!((size.frames, size.bytes), (3, expected.len() as u64));
        assert!(w.finish().is_err());
        assert!(w.append(1, 3, &samples, &mut scratch).is_err());
        let dest = w.into_inner();
        assert_eq!(dest.bytes, expected);
        for (call, prefix) in o::failures(&dest.trace) {
            for n in [Some(prefix), None] {
                if n.is_none() && prefix != 0 {
                    continue;
                }
                let s = Destination { fault: Some((call, n)), ..Destination::default() };
                let mut w = writer(s, format, SizeMode::Strict, limits());
                let result = w.begin().and_then(|_| w.append(1, 3, &samples, &mut scratch)).and_then(|_| w.finish());
                if let Some(k) = n {
                    assert!(matches!(result,Err(WriteError::Short{actual,..}) if actual==k));
                } else {
                    assert!(matches!(result, Err(WriteError::Io { .. })));
                }
                assert!(w.finish().is_err());
            }
        }
    }
}

#[test]
fn float_blocks() {
    let mut w = Writer::new(Destination::default(), Format::AifcFloat32, 2, NonZeroU32::new(48000).unwrap(), SizeMode::Strict, limits());
    w.begin().unwrap();
    for &word in &o::F32[8..] {
        assert!(matches!(
            w.append(2, 1, &[0, word].map(Sample::Float32), &mut [0; 8]),
            Err(WriteError::Nonfinite(Location { frame: 0, channel: 1 }))
        ));
        assert_eq!(w.accepted(), 0);
    }
    for block in o::F32[..8].as_chunks::<4>().0 {
        let samples = block.iter().copied().map(Sample::Float32).collect::<Vec<_>>();
        w.append(2, 2, &samples, &mut [0; 16]).unwrap();
    }
    let size = w.finish().unwrap();
    let bytes = w.into_inner().bytes;
    assert_eq!(size.bytes, bytes.len() as u64);
    let expected = o::float_export();
    // Allow the exporter to choose its own description and chunk order.
    let pos = bytes.windows(4).position(|t| t == b"SSND").unwrap();
    assert_eq!(&bytes[pos..pos + 48], &expected[56..]);
    assert!(bytes.windows(4).any(|t| t == b"fl32"));
}

#[test]
fn capacity_boundaries() {
    for (mode, n) in [(SizeMode::Strict, 1073741800u64), (SizeMode::Unsigned, 2147483624)] {
        let mut w = writer(Destination::default(), Format::Aiff16, mode, limits());
        w.begin().unwrap();
        for _ in 0..2 {
            let size = w.fit(n).unwrap();
            assert_eq!(size.bytes, 54 + 2 * n);
            assert_eq!(size.unsigned_required, n > 1073741800);
            assert!(matches!(w.fit(n + 1), Err(FitError::FormLength)));
            assert!(matches!(w.fit(u64::MAX), Err(FitError::FrameCount)));
            assert_eq!(w.accepted(), 0);
        }
    }
    let mut policy = limits();
    policy.extent = 58;
    let mut w = writer(Destination::default(), Format::Aiff16, SizeMode::Strict, policy);
    w.begin().unwrap();
    let samples = [Sample::Signed(-1); 2];
    w.append(1, 1, &samples[..1], &mut [0; 2]).unwrap();
    assert!(w.fit(2).is_err());
    assert!(w.append(1, 2, &samples, &mut [0; 4]).is_err());
    assert_eq!(w.accepted(), 1);
    assert_eq!(w.fit(1).unwrap().bytes, 58);
    w.append(1, 1, &samples[..1], &mut [0; 2]).unwrap();
    assert_eq!(w.finish().unwrap().bytes, 58);
    assert_eq!(&w.into_inner().bytes[54..], &[255; 4]);
}

fn measured(policy: Limits) -> Result<Resources, Error> {
    let mut tags = [[0; 4]; 3];
    let mut p = Inspector::new(SizeMode::Strict, policy, None, Some(&mut tags));
    walk(&mut p, &o::reordered(), 23)?;
    Ok(p.usage())
}

#[test]
fn budgets_and_mutations() {
    let baseline = measured(limits()).unwrap();
    macro_rules! check {
        ($field:ident) => {
            for (n,ok) in o::boundaries(baseline.$field) {
                let mut policy=limits();
                policy.$field=n;
                let r=measured(policy);
                if ok {assert!(r.is_ok(),stringify!($field))}
                else {assert!(matches!(r,Err(Error::Limit{limit,..}) if limit==n),stringify!($field))}
            }
        };
    }
    check!(extent);
    check!(inspected);
    check!(skipped);
    check!(chunks);
    check!(metadata_bytes);
    check!(descriptors);
    check!(requests);
    check!(channels);
    check!(frames);
    check!(work);
    for v in o::mutations(&o::reordered()) {
        let mut policy = limits();
        policy.extent = 512;
        policy.work = 2048;
        policy.requests = 128;
        let mut p = Inspector::new(SizeMode::Unsigned, policy, None, None);
        let mut prior = 0;
        for step in 0..=v.len() {
            if p.layout().is_some() {
                break;
            }
            let n = p.need().unwrap();
            assert!(n.bytes > 0);
            let i = usize::try_from(n.offset).unwrap();
            assert!(i <= v.len());
            let end = (i + 1).min(v.len());
            let result = p.feed(n.offset, &v[i..end], end == v.len());
            let usage = p.usage();
            assert!((prior..=2048).contains(&usage.work));
            prior = usage.work;
            if result.is_err() {
                break;
            }
            if let Some(next) = p.need() {
                assert!(next.offset > n.offset);
            }
            assert!(step < v.len());
        }
    }
}

#[test]
fn shortened_source_and_scratch() {
    let v = o::reordered();
    let p = inspect(&v).unwrap();
    let l = p.layout().unwrap();
    let mut scratch = [0; 3];
    let mut r = Reader::new(l, Padding::Warn, limits(), &mut scratch).unwrap();
    let mut out = [Sample::Signed(0); 2];
    assert!(matches!(r.read(30, &v[30..35], true, &mut out), Err(ReadError::Input(Error::Truncated(_)))));
    assert!(r.progress().next_frame < 2);
    for (n, ok) in o::boundaries(3) {
        let mut policy = limits();
        policy.scratch = n;
        assert_eq!(Reader::new(l, Padding::Warn, policy, &mut scratch).is_ok(), ok);
    }
    for (n, ok) in o::boundaries(6) {
        let mut policy = limits();
        policy.block_bytes = n;
        let mut r = Reader::new(l, Padding::Warn, policy, &mut scratch).unwrap();
        assert_eq!(r.read(30, &v[30..36], true, &mut out).is_ok(), ok);
    }
}

#[test]
fn single_block_fit_honors_packing_limits() {
    let mut probe = writer(Destination::default(), Format::Aiff24, SizeMode::Strict, limits());
    probe.begin().unwrap();
    let header = probe.usage();
    let n = header.scratch.max(header.block_bytes).max(54).div_ceil(6) * 2;
    assert!(n <= 1024);
    let ceiling = 3 * n;
    let count = u32::try_from(n).unwrap();
    let samples = vec![Sample::Signed(1); n as usize + 1];
    let mut scratch = vec![0; ceiling as usize + 3];
    for scratch_limit in [false, true] {
        let mut policy = limits();
        if scratch_limit {
            policy.scratch = ceiling
        } else {
            policy.block_bytes = ceiling
        }
        let mut w = writer(Destination::default(), Format::Aiff24, SizeMode::Strict, policy);
        w.begin().unwrap();
        for _ in 0..2 {
            assert!(matches!(w.fit(n+1),Err(FitError::Policy(Error::Limit{limit,..})) if limit==ceiling));
            assert_eq!(w.fit(n).unwrap().bytes, 54 + ceiling);
        }
        assert!(w.append(1, count + 1, &samples, &mut scratch).is_err());
        assert_eq!(w.accepted(), 0);
        w.append(1, count, &samples[..n as usize], &mut scratch[..ceiling as usize]).unwrap();
        assert_eq!(w.finish().unwrap().bytes, 54 + ceiling);
    }
}

fn odd_prefix(work: u64) -> Writer<Destination> {
    let mut policy = limits();
    policy.work = work;
    let mut w = writer(Destination::default(), Format::Aiff24, SizeMode::Strict, policy);
    w.begin().unwrap();
    w.append(1, 1, &[Sample::Signed(-1)], &mut [0; 3]).unwrap();
    w
}

#[test]
fn refusal_preserves_finish_budget_including_pad() {
    let mut baseline = odd_prefix(u64::MAX);
    let prefix_work = baseline.usage().work;
    assert_eq!(baseline.finish().unwrap().bytes, 58);
    let total = baseline.usage().work;
    assert!(total >= prefix_work);
    let expected = o::file(1, 1, 24, None, &[255; 3]);
    assert_eq!(baseline.into_inner().bytes, expected);
    for second in [0, 8388608] {
        let mut w = odd_prefix(total);
        let block = [Sample::Signed(0), Sample::Signed(second)];
        assert!(w.append(1, 2, &block, &mut [0; 6]).is_err());
        assert_eq!(w.accepted(), 1);
        assert_eq!(w.finish().unwrap().bytes, 58);
        assert!(w.usage().work <= total);
        assert_eq!(w.into_inner().bytes, expected);
    }

    // Three more frames would leave an even payload and eliminate the pad.
    let good = [1, 2, 8388607].map(Sample::Signed);
    let mut control = odd_prefix(u64::MAX);
    control.append(1, 3, &good, &mut [0; 9]).unwrap();
    assert_eq!(control.finish().unwrap().bytes, 66);
    let full_work = control.usage().work;
    let mut exact = odd_prefix(full_work);
    exact.append(1, 3, &good, &mut [0; 9]).unwrap();
    assert_eq!(exact.finish().unwrap().bytes, 66);
    assert_eq!(exact.usage().work, full_work);
    let mut w = odd_prefix(full_work);
    let before = w.usage().work;
    let invalid = [1, 2, 8388608].map(Sample::Signed);
    assert!(matches!(w.append(1, 3, &invalid, &mut [0; 9]), Err(WriteError::OutOfWidth(_))));
    assert!(w.usage().work > before);
    assert_eq!(w.accepted(), 1);
    assert_eq!(w.finish().unwrap().bytes, 58);
    assert!(w.usage().work <= full_work);
    assert_eq!(w.into_inner().bytes, expected);
}

#[test]
fn forward_only_inspection_needs_audio_replay_even_after_common() {
    let v = o::file(1, 2, 16, None, &[0, 1, 0, 2]);
    for cut in 0..=v.len() {
        let mut p = Inspector::new(SizeMode::Strict, limits(), None, None);
        walk(&mut p, &v, cut).unwrap();
        let l = p.layout().unwrap();
        assert!(!l.sound_before_common);
        assert_eq!(l.sound.as_ref().unwrap().audio, 54..58);
        assert!(p.replay_needed());
    }
    for empty in o::valid_empty() {
        let p = inspect(&empty).unwrap();
        assert!(!p.replay_needed());
    }
}

#[test]
fn strict_buffered_failure_is_stable_or_budgeted() {
    let v = o::file(1, 1, 12, None, &[255, 247]);
    let p = inspect(&v).unwrap();
    let l = p.layout().unwrap();
    let mut scratch = [0; 2];
    let mut out = [Sample::Signed(77)];
    let mut r = Reader::new(l, Padding::Reject, limits(), &mut scratch).unwrap();
    assert_eq!(r.read(54, &v[54..55], false, &mut out).unwrap().consumed, 1);
    assert!(matches!(r.read(55, &v[55..], true, &mut out), Err(ReadError::Noncanonical(Location { frame: 0, channel: 0 }))));
    let first = r.usage();
    assert!(first.work > 0);
    let mut policy = limits();
    policy.work = first.work;
    let mut r = Reader::new(l, Padding::Reject, policy, &mut scratch).unwrap();
    assert_eq!(r.read(54, &v[54..55], false, &mut out).unwrap().consumed, 1);
    assert!(matches!(r.read(55, &v[55..], true, &mut out), Err(ReadError::Noncanonical(Location { frame: 0, channel: 0 }))));
    assert_eq!(r.usage().work, first.work);
    for _ in 0..128 {
        let at = r.progress().need.map_or(56, |need| need.offset);
        assert!((54..=56).contains(&at));
        let result = r.read(at, &v[at as usize..], true, &mut out);
        assert_eq!(r.progress().next_frame, 0);
        assert_eq!(out, [Sample::Signed(77)]);
        let usage = r.usage();
        assert_eq!(usage.work, first.work);
        match result {
            Err(ReadError::Input(Error::Limit { .. })) => return,
            Err(ReadError::Noncanonical(Location { frame: 0, channel: 0 })) => {
                // A cached rejection must not inspect input again.
                assert_eq!(usage.inspected, first.inspected);
            }
            _ => panic!("unexpected retry outcome"),
        }
    }
}

// Four mono 24-bit frames. The first read returns one frame and optionally
// stages the first two bytes of the second frame.
fn seek_input() -> Vec<u8> {
    o::file(1, 4, 24, None, &o::hex("000001 123456 800000 ffffff"))
}

fn stage_seek_input(reader: &mut Reader<'_>, v: &[u8], count: usize) {
    let mut out = [Sample::Signed(0); 4];
    let p = reader.read(54, &v[54..54 + count], false, &mut out).unwrap();
    assert_eq!((p.consumed, p.produced, p.next_frame), (count, 1, 1));
    assert_eq!(out[0], Sample::Signed(1));
    assert_eq!(reader.usage().skipped, 0);
}

fn unchanged_seek_cursor(reader: &Reader<'_>, count: usize) {
    let p = reader.progress();
    assert_eq!((p.consumed, p.produced, p.next_frame), (0, 0, 1));
    let need = p.need.expect("unread audio remains");
    assert_eq!(need.offset, 54 + count as u64);
    assert_eq!(need.bytes, 6 - count as u64);
}

fn complete_second_frame(reader: &mut Reader<'_>, v: &[u8], count: usize) {
    let mut out = [Sample::Signed(0)];
    let p = reader.read(54 + count as u64, &v[54 + count..60], false, &mut out).unwrap();
    assert_eq!((p.consumed, p.produced, p.next_frame), (6 - count, 1, 2));
    assert_eq!(out[0], Sample::Signed(0x123456));
}

#[test]
fn failed_seek_resets_last_call_only() {
    let v = seek_input();
    let inspector = inspect(&v).unwrap();
    let l = inspector.layout().unwrap();
    for count in [3, 5] {
        let mut scratch = [0; 3];
        let mut reader = Reader::new(l, Padding::Warn, limits(), &mut scratch).unwrap();
        stage_seek_input(&mut reader, &v, count);
        assert!(reader.seek(5).is_err());
        unchanged_seek_cursor(&reader, count);
        assert_eq!(reader.usage().skipped, 0);
        let spent = reader.usage().work;
        complete_second_frame(&mut reader, &v, count);
        assert!(reader.usage().work >= spent);

        let mut probe = Reader::new(l, Padding::Warn, limits(), &mut scratch).unwrap();
        stage_seek_input(&mut probe, &v, count);
        let used = probe.usage().work;
        let mut policy = limits();
        policy.work = used;
        let mut tight = Reader::new(l, Padding::Warn, policy, &mut scratch).unwrap();
        stage_seek_input(&mut tight, &v, count);
        assert!(matches!(tight.seek(3),Err(Error::Limit{limit,..}) if limit==used));
        unchanged_seek_cursor(&tight, count);
        assert_eq!(tight.usage().skipped, 0);
        assert_eq!(tight.usage().work, used);
        if count == 5 {
            assert_eq!(&scratch[..2], &[0x12, 0x34]);
        }
    }
}

#[test]
fn zero_seek_distance_and_failed_retry() {
    let v = seek_input();
    let inspector = inspect(&v).unwrap();
    let l = inspector.layout().unwrap();
    for count in [3, 5] {
        let mut policy = limits();
        policy.skipped = 0;
        let mut scratch = [0; 3];
        let mut r = Reader::new(l, Padding::Warn, policy, &mut scratch).unwrap();
        stage_seek_input(&mut r, &v, count);
        for target in [3, 3, 0] {
            assert!(matches!(r.seek(target), Err(Error::Limit { limit: 0, .. })));
            unchanged_seek_cursor(&r, count);
            assert_eq!(r.usage().skipped, 0);
        }
        // Returning to the current frame rewinds any staged bytes.
        if count == 3 {
            assert_eq!(r.seek(1).unwrap().next_frame, 1);
        } else {
            assert!(matches!(r.seek(1), Err(Error::Limit { limit: 0, .. })));
            unchanged_seek_cursor(&r, count);
        }
        complete_second_frame(&mut r, &v, count);
        assert_eq!(r.usage().skipped, 0);
    }
}

#[test]
fn cumulative_seek_distance_uses_next_unread_byte() {
    let v = seek_input();
    let inspector = inspect(&v).unwrap();
    let l = inspector.layout().unwrap();
    // From 59 to 63 costs four. Back to 57 costs six more.
    for budget in [9, 10] {
        let mut policy = limits();
        policy.skipped = budget;
        let mut scratch = [0; 3];
        let mut r = Reader::new(l, Padding::Warn, policy, &mut scratch).unwrap();
        stage_seek_input(&mut r, &v, 5);
        assert_eq!(r.seek(3).unwrap().next_frame, 3);
        assert_eq!(r.usage().skipped, 4);
        let (frame, at, word, travel) = if budget == 10 {
            assert_eq!(r.seek(1).unwrap().next_frame, 1);
            (1, 57, 0x123456, 10)
        } else {
            for _ in 0..2 {
                assert!(matches!(r.seek(1), Err(Error::Limit { limit: 9, used: 4, .. })));
                assert_eq!(r.progress().next_frame, 3);
                assert_eq!(r.usage().skipped, 4);
            }
            assert_eq!(r.seek(2).unwrap().next_frame, 2);
            (2, 60, -8388608, 7)
        };
        assert_eq!(r.usage().skipped, travel);
        assert_eq!(r.seek(frame).unwrap().next_frame, frame);
        assert!(matches!(r.seek(frame + 1), Err(Error::Limit { .. })));
        assert_eq!(r.usage().skipped, travel);
        let mut out = [Sample::Signed(0)];
        let p = r.read(at as u64, &v[at..at + 3], false, &mut out).unwrap();
        assert_eq!(p.next_frame, frame + 1);
        assert_eq!(out[0], Sample::Signed(word));
    }
}

#[test]
fn rewind_staged_bytes_exactly() {
    let v = seek_input();
    let inspector = inspect(&v).unwrap();
    let mut policy = limits();
    policy.skipped = 2;
    let mut scratch = [0; 3];
    let mut r = Reader::new(inspector.layout().unwrap(), Padding::Warn, policy, &mut scratch).unwrap();
    stage_seek_input(&mut r, &v, 5);
    assert_eq!(r.seek(1).unwrap().next_frame, 1);
    assert_eq!(r.usage().skipped, 2);
    complete_second_frame(&mut r, &v, 3);
}

mod contiguous_acceptance {
    use super::*;

    const SENTINEL: Sample = Sample::Float64(0xfeed_face);
    const FRAMES: usize = 6;

    fn vectors() -> [(Vec<u8>, [Sample; 12]); 2] {
        let pcm = o::hex(
            "800000 7fffff ffffff 000000 000001 800001
                        7ffffe ff0000 123456 fedcba 000080 ffff80",
        );
        let codes = [-8388608, 8388607, -1, 0, 1, -8388607, 8388606, -65536, 0x123456, -0x12346, 128, -128];
        [(o::file(2, 6, 24, None, &pcm), codes.map(Sample::Signed)), (o::floats()[0].1.clone(), o::F32.map(Sample::Float32))]
    }

    fn assert_words(dst: &[Sample], expected: &[Sample], frames: usize) {
        let n = 2 * frames;
        assert_eq!(&dst[..n], &expected[..n]);
        assert!(dst[n..].iter().all(|&word| word == SENTINEL));
    }

    fn check_need(p: &Progress, base: u64, stride: usize, at: usize) {
        assert!(p.warning.is_none());
        if at == FRAMES * stride {
            assert!(p.need.is_none());
        } else {
            let need = p.need.as_ref().unwrap();
            assert_eq!(need.offset, base + at as u64);
            assert_eq!(need.bytes, (stride - at % stride) as u64);
        }
    }

    #[test]
    fn every_prefix_and_destination_partition() {
        for (file, expected) in vectors() {
            let inspector = inspect(&file).unwrap();
            let l = inspector.layout().unwrap();
            let base = l.sound.as_ref().unwrap().audio.start;
            let data = &file[base as usize..];
            let stride = l.stride as usize;
            for cut in 1..=data.len() {
                for capacity in [1, 2, 4, 6] {
                    let mut scratch = [0; 8];
                    let mut reader = Reader::new(l, Padding::Warn, limits(), &mut scratch).unwrap();
                    let mut at = 0;
                    let mut done = 0;
                    while at < data.len() {
                        let end = if at < cut { cut } else { data.len() };
                        let mut dst = [SENTINEL; 14];
                        let p = reader.read(base + at as u64, &data[at..end], end == data.len(), &mut dst[..capacity * 2]).unwrap();
                        let next = end.min((done + capacity) * stride);
                        assert!(next > at);
                        assert_eq!(p.consumed, next - at);
                        assert_eq!(p.produced, next / stride - done);
                        assert_eq!(p.next_frame as usize, next / stride);
                        assert_words(&dst, &expected[2 * done..], p.produced);
                        check_need(&p, base, stride, next);
                        at = next;
                        done = next / stride;
                    }
                    assert_eq!(done, FRAMES);
                    assert_eq!(reader.usage().inspected, data.len() as u64);
                }
            }
        }
    }

    #[test]
    fn eof_and_seek_after_partial_prefix() {
        for (file, expected) in vectors() {
            let inspector = inspect(&file).unwrap();
            let l = inspector.layout().unwrap();
            let base = l.sound.as_ref().unwrap().audio.start;
            let data = &file[base as usize..];
            let stride = l.stride as usize;
            for cut in 1..data.len() {
                let mut scratch = [0; 8];
                let mut dst = [SENTINEL; 14];
                let mut r = Reader::new(l, Padding::Warn, limits(), &mut scratch).unwrap();
                let result = r.read(base, &data[..cut], true, &mut dst);
                assert!(matches!(result,Err(ReadError::Input(Error::Truncated(Need{offset,..})))
                    if offset==base+cut as u64));
                let p = r.progress();
                assert_eq!((p.consumed, p.produced, p.next_frame as usize), (cut, cut / stride, cut / stride));
                assert_words(&dst, &expected, cut / stride);
                assert_eq!(r.usage().inspected, cut as u64);
                check_need(&p, base, stride, cut);

                let mut r = Reader::new(l, Padding::Warn, limits(), &mut scratch).unwrap();
                r.read(base, &data[..cut], false, &mut dst).unwrap();
                let mut previous = cut;
                let mut skipped = 0;
                for target in [4, 1, 0] {
                    let at = target * stride;
                    let pos = r.seek(target as u32).unwrap();
                    skipped += previous.abs_diff(at);
                    assert_eq!(r.usage().skipped, skipped as u64);
                    assert_eq!(pos.next_frame as usize, target);
                    dst.fill(SENTINEL);
                    let p = r.read(base + at as u64, &data[at..], true, &mut dst).unwrap();
                    assert_eq!((p.consumed, p.produced), (data.len() - at, FRAMES - target));
                    assert_words(&dst, &expected[2 * target..], FRAMES - target);
                    previous = data.len();
                }
            }
        }
    }

    #[derive(Default)]
    struct Model {
        at: usize,
        requests: u64,
        work: u64,
    }

    impl Model {
        // Count a request only once its initial work charge succeeds.
        // A denied inspection retains the work charge for that fragment.
        fn advance(&mut self, policy: &Limits, stride: usize, stop: usize) -> Option<(&'static str, u64, u64, u64)> {
            if self.work == policy.work {
                return Some(("work", policy.work, self.work, self.work + 1));
            }
            self.work += 1;
            self.requests += 1;
            while self.at < stop {
                let end = stop.min((self.at / stride + 1) * stride);
                let charge = (end - self.at) as u64;
                if self.work + charge > policy.work {
                    return Some(("work", policy.work, self.work, self.work + charge));
                }
                self.work += charge;
                if end as u64 > policy.inspected {
                    return Some(("inspected", policy.inspected, self.at as u64, end as u64));
                }
                self.at = end;
            }
            None
        }
    }

    fn trace(l: &Layout, file: &[u8], words: &[Sample], policy: Limits, window: usize, split: usize) {
        let base = l.sound.as_ref().unwrap().audio.start;
        let data = &file[base as usize..];
        let stride = l.stride as usize;
        let mut scratch = [0; 8];
        let mut r = Reader::new(l, Padding::Warn, policy, &mut scratch).unwrap();
        let mut model = Model::default();
        while model.at < data.len() {
            let start = model.at;
            let done = start / stride;
            let end = if start < split { split } else { data.len() };
            let stop = end.min((done + window) * stride);
            let denied = model.advance(&policy, stride, stop);
            let mut dst = [SENTINEL; 14];
            let result = r.read(base + start as u64, &data[start..end], false, &mut dst[..window * 2]);
            let p = r.progress();
            let produced = model.at / stride - done;
            assert_eq!((p.consumed, p.produced), (model.at - start, produced));
            assert_eq!(p.next_frame as usize, model.at / stride);
            assert_words(&dst, &words[2 * done..], produced);
            check_need(&p, base, stride, model.at);
            let usage = r.usage();
            assert_eq!(usage.inspected, model.at as u64);
            assert_eq!(usage.work, model.work);
            assert_eq!(usage.requests, model.requests);
            assert_eq!(usage.skipped, 0);
            if let Some(expected) = denied {
                match result {
                    Err(ReadError::Input(Error::Limit { resource, limit, used, required })) => {
                        assert_eq!((resource, limit, used, required), expected);
                    }
                    _ => panic!("expected a limit refusal at byte {}", model.at),
                }
                return;
            }
            let ok = result.unwrap();
            assert_eq!((ok.consumed, ok.produced), (p.consumed, p.produced));
            assert!(ok.consumed > 0);
        }
    }

    #[test]
    fn exhaustive_byte_and_work_denials() {
        for (file, words) in vectors() {
            let inspector = inspect(&file).unwrap();
            let l = inspector.layout().unwrap();
            let stride = l.stride as usize;
            for split in [0, 1, 2 * stride + 1, 3 * stride - 1] {
                for window in [1, FRAMES] {
                    // Six one-frame reads plus at most one split request.
                    for budget in 0..=(FRAMES * stride + FRAMES + 1) as u64 {
                        let mut policy = limits();
                        policy.work = budget;
                        trace(l, &file, &words, policy, window, split);
                    }
                    for budget in 0..=(FRAMES * stride) as u64 {
                        let mut policy = limits();
                        policy.inspected = budget;
                        trace(l, &file, &words, policy, window, split);
                    }
                }
            }
        }
    }
}

mod writer_charges {
    use super::*;

    fn charged(before: Resources, after: Resources, bytes: u64, released_pad: bool) {
        assert_eq!(after.work, before.work + 1 + bytes + u64::from(released_pad));
        assert_eq!(after.inspected, before.inspected + bytes);
    }

    #[test]
    fn first_sample_error_and_full_charge() {
        for (format, width, valid, bad, wrong) in [
            (Format::Aiff16, 2, Sample::Signed(1), Sample::Signed(-32769), Sample::Float32(0)),
            (Format::Aiff24, 3, Sample::Signed(-1), Sample::Signed(8388608), Sample::Float64(0)),
            (Format::AifcFloat32, 4, Sample::Float32(1), Sample::Float32(0x7fc12345), Sample::Signed(0)),
        ] {
            let mut w = Writer::new(Destination::default(), format, 3, NonZeroU32::new(48000).unwrap(), SizeMode::Strict, limits());
            w.begin().unwrap();
            let mut scratch = [0; 48];
            for first in 0..12 {
                for wrong_first in [false, true] {
                    let mut block = [valid; 12];
                    block[first] = if wrong_first { wrong } else { bad };
                    if first < 11 {
                        block[first + 1] = if wrong_first { bad } else { wrong };
                    }
                    let before = w.usage();
                    let result = w.append(3, 4, &block, &mut scratch);
                    if wrong_first {
                        assert!(matches!(result, Err(WriteError::Input(Error::Shape))));
                    } else {
                        let position = match result {
                            Err(WriteError::Nonfinite(p)) if width == 4 => p,
                            Err(WriteError::OutOfWidth(p)) if width != 4 => p,
                            _ => panic!("expected first invalid word at {first}"),
                        };
                        assert_eq!(position.frame as usize, first / 3);
                        assert_eq!(position.channel as usize, first % 3);
                    }
                    charged(before, w.usage(), 12 * width, false);
                    assert_eq!(w.accepted(), 0);
                }
            }
            let before = w.usage();
            w.append(3, 4, &[valid; 12], &mut scratch).unwrap();
            charged(before, w.usage(), 12 * width, false);
            assert_eq!(w.finish().unwrap().frames, 4);
            let destination = w.into_inner();
            let mut clean = Writer::new(Destination::default(), format, 3, NonZeroU32::new(48000).unwrap(), SizeMode::Strict, limits());
            clean.begin().unwrap();
            clean.append(3, 4, &[valid; 12], &mut [0; 48]).unwrap();
            clean.finish().unwrap();
            let control = clean.into_inner();
            assert_eq!(destination.trace, control.trace);
            assert_eq!(destination.bytes, control.bytes);
        }
    }

    #[test]
    fn rejected_attempts_exhaust_one_ceiling_and_keep_odd_prefix() {
        let mut baseline = odd_prefix(u64::MAX);
        let prefix = baseline.usage();
        baseline.finish().unwrap();
        let finished = baseline.usage();
        let clean = baseline.into_inner();
        let expected = o::file(1, 1, 24, None, &[255; 3]);
        assert_eq!(clean.bytes, expected);
        for work_limit in [true, false] {
            let mut policy = limits();
            if work_limit {
                policy.work = finished.work + 3 * 7;
            } else {
                policy.inspected = finished.inspected + 3 * 6;
            }
            let mut w = writer(Destination::default(), Format::Aiff24, SizeMode::Strict, policy);
            w.begin().unwrap();
            w.append(1, 1, &[Sample::Signed(-1)], &mut [0; 3]).unwrap();
            let mut scratch = [0; 6];
            for block in [[8388608, 0], [0, -8388609], [8388608, -8388609]] {
                let before = w.usage();
                assert!(matches!(w.append(1, 2, &block.map(Sample::Signed), &mut scratch), Err(WriteError::OutOfWidth(_))));
                charged(before, w.usage(), 6, false);
                assert_eq!(w.accepted(), 1);
            }
            assert_eq!(w.usage().work, prefix.work + 21);
            assert_eq!(w.usage().inspected, prefix.inspected + 18);
            for block in [[0, 8388608], [0, 0]] {
                let result = w.append(1, 2, &block.map(Sample::Signed), &mut scratch);
                assert!(matches!(result, Err(WriteError::Fit(FitError::Policy(Error::Limit { .. }))) | Err(WriteError::Input(Error::Limit { .. }))));
                assert_eq!(w.accepted(), 1);
                assert_eq!(w.usage().work, prefix.work + 21);
                assert_eq!(w.usage().inspected, prefix.inspected + 18);
            }
            let size = w.finish().unwrap();
            assert_eq!((size.frames, size.bytes), (1, 58));
            assert_eq!(w.usage().work, finished.work + 21);
            assert_eq!(w.usage().inspected, finished.inspected + 18);
            let actual = w.into_inner();
            assert_eq!(actual.trace, clean.trace);
            assert_eq!(actual.bytes, expected);
        }
    }

    #[test]
    fn partition_changes_step_count_and_rejection_scope() {
        for lengths in [&[3_usize][..], &[1, 2], &[2, 1], &[1, 1, 1]] {
            for reject in [false, true] {
                let mut w = writer(Destination::default(), Format::Aiff24, SizeMode::Strict, limits());
                w.begin().unwrap();
                let start = w.usage();
                let samples = [-8388608, -1, if reject { 8388608 } else { 8388607 }].map(Sample::Signed);
                let mut accepted = 0;
                for &n in lengths {
                    let before = w.usage();
                    let prior = accepted;
                    let result = w.append(1, n as u32, &samples[accepted..accepted + n], &mut [0; 9]);
                    if reject && accepted + n == 3 {
                        assert!(matches!(result, Err(WriteError::OutOfWidth(_))));
                    } else {
                        result.unwrap();
                        accepted += n;
                    }
                    let released = prior % 2 == 1 && accepted.is_multiple_of(2);
                    charged(before, w.usage(), 3 * n as u64, released);
                    assert_eq!(w.accepted() as usize, accepted);
                }
                // Only three individual appends cross odd to even here.
                let releases = u64::from(lengths.len() == 3);
                assert_eq!(w.usage().work, start.work + 9 + lengths.len() as u64 + releases);
                assert_eq!(w.usage().inspected, start.inspected + 9);
                let size = w.finish().unwrap();
                let payload = o::hex("800000 ffffff 7fffff");
                let expected = o::file(1, accepted as u32, 24, None, &payload[..accepted * 3]);
                assert_eq!(size.bytes, expected.len() as u64);
                assert_eq!(w.into_inner().bytes, expected);
            }
        }
    }

    #[test]
    fn odd_rejection_keeps_pad_until_success() {
        let mut w = odd_prefix(u64::MAX);
        let before = w.usage();
        assert!(matches!(w.append(1, 1, &[Sample::Signed(8388608)], &mut [0; 3]), Err(WriteError::OutOfWidth(_))));
        charged(before, w.usage(), 3, false);
        assert_eq!(w.accepted(), 1);
        let retry = w.usage();
        w.append(1, 1, &[Sample::Signed(1)], &mut [0; 3]).unwrap();
        charged(retry, w.usage(), 3, true);
        assert_eq!(w.finish().unwrap().bytes, 60);
        assert_eq!(w.into_inner().bytes, o::file(1, 2, 24, None, &[255, 255, 255, 0, 0, 1]));
    }
}

mod bounds26 {
    use super::*;

    const MARK: Sample = Sample::Float64(0x1234_5678_90ab_cdef);

    fn check_tail(file: &[u8], start: usize, width: usize, expected: [Sample; 3]) {
        let inspector = inspect(file).unwrap();
        let layout = inspector.layout().unwrap();
        let end = start + 3 * width;
        assert_eq!(layout.channels, 1);
        assert_eq!(layout.frames, 3);
        assert_eq!(layout.stride as usize, width);
        assert_eq!(layout.sound.as_ref().unwrap().audio, start as u64..end as u64);
        assert!(file.len() - end >= width);
        for cut in 0..3 * width {
            let mut scratch = [0; 4];
            let mut reader = Reader::new(layout, Padding::Warn, limits(), &mut scratch).unwrap();
            let mut out = [MARK; 32];
            let done = cut / width;
            if cut > 0 {
                let p = reader.read(start as u64, &file[start..start + cut], false, &mut out).unwrap();
                assert_eq!((p.consumed, p.produced, p.next_frame as usize), (cut, done, done));
                assert_eq!(&out[..done], &expected[..done]);
                assert!(out[done..].iter().all(|&word| word == MARK));
                out.fill(MARK);
            }
            let at = start + cut;
            let p = reader.read(at as u64, &file[at..], true, &mut out).unwrap();
            assert_eq!((p.consumed, p.produced, p.next_frame), (end - at, 3 - done, 3));
            assert!(p.need.is_none() && p.warning.is_none());
            assert_eq!(&out[..3 - done], &expected[done..]);
            assert!(out[3 - done..].iter().all(|&word| word == MARK));
            assert_eq!(reader.usage().inspected, (end - start) as u64);
            for tail in [&file[end..], &file[end..], &file[end..end]] {
                out.fill(MARK);
                let eof = reader.read(end as u64, tail, true, &mut out).unwrap();
                assert_eq!((eof.consumed, eof.produced, eof.next_frame), (0, 0, 3));
                assert!(eof.need.is_none() && eof.warning.is_none());
                let cursor = reader.progress();
                assert_eq!((cursor.consumed, cursor.produced, cursor.next_frame), (0, 0, 3));
                assert!(cursor.need.is_none());
                assert_eq!(out, [MARK; 32]);
                assert_eq!(reader.usage().inspected, (end - start) as u64);
            }
        }
    }

    #[test]
    fn signed24_stops_before_pad_and_annotation() {
        let file = o::form(*b"AIFF", &[o::common(1, 3, 24, None, b""), o::sound(&o::hex("800000 123456 7fffff")), o::chunk(*b"ANNO", b"abc")]);
        assert_eq!(&file[63..68], b"\0ANNO");
        check_tail(&file, 54, 3, [-8388608, 0x123456, 8388607].map(Sample::Signed));
    }

    #[test]
    fn float32_stops_before_sound_alignment_slack() {
        // Three frames in a 16-byte block, with a complete fourth word in slack.
        let file = o::form(
            *b"AIFC",
            &[
                o::chunk(*b"FVER", &o::VERSION.to_be_bytes()),
                o::common(1, 3, 32, Some(*b"fl32"), b""),
                o::chunk(*b"SSND", &o::hex("00000000 00000010 80000000 7fc12345 00000001 3f800000")),
            ],
        );
        check_tail(&file, 72, 4, [0x80000000, 0x7fc12345, 1].map(Sample::Float32));
    }

    #[test]
    fn signed16_stops_before_following_chunk_and_storage_tail() {
        let mut file = o::form(*b"AIFF", &[o::common(1, 3, 16, None, b""), o::sound(&o::hex("8000 0102 7fff")), o::chunk(*b"NAME", b"abcd")]);
        file.extend([0xde, 0xad, 0xbe, 0xef]);
        assert_eq!(&file[60..64], b"NAME");
        check_tail(&file, 54, 2, [-32768, 0x0102, 32767].map(Sample::Signed));
    }

    #[test]
    fn exact_work_edge_preserves_pad_after_sample_rejection() {
        let mut control = odd_prefix(u64::MAX);
        let prefix = control.usage();
        assert_eq!(control.finish().unwrap().bytes, 58);
        let finished = control.usage();
        let clean = control.into_inner();
        // Rejection costs one request plus nine inspected bytes. A successful
        // append would instead release the original pad and finish unpadded.
        let budget = finished.work + 10;
        let mut w = odd_prefix(budget);
        assert_eq!(w.fit(3).unwrap().bytes, 66);
        let invalid = [1, 2, 8388608].map(Sample::Signed);
        assert!(matches!(w.append(1, 3, &invalid, &mut [0; 9]), Err(WriteError::OutOfWidth(_))));
        assert_eq!(w.accepted(), 1);
        assert_eq!(w.usage().work, prefix.work + 10);
        assert_eq!(w.usage().inspected, prefix.inspected + 9);
        let size = w.finish().unwrap();
        assert_eq!((size.frames, size.bytes), (1, 58));
        assert_eq!(w.usage().work, budget);
        let dest = w.into_inner();
        assert_eq!(dest.trace, clean.trace);
        assert_eq!(dest.bytes, o::file(1, 1, 24, None, &[255; 3]));

        let mut tight = odd_prefix(budget - 1);
        assert!(tight.fit(3).is_err());
        assert!(matches!(
            tight.append(1, 3, &invalid, &mut [0; 9]),
            Err(WriteError::Fit(FitError::Policy(Error::Limit { .. }))) | Err(WriteError::Input(Error::Limit { .. }))
        ));
        assert_eq!(tight.accepted(), 1);
        assert_eq!(tight.usage().work, prefix.work);
        assert_eq!(tight.usage().inspected, prefix.inspected);
        assert_eq!(tight.finish().unwrap().bytes, 58);
        assert_eq!(tight.into_inner().bytes, clean.bytes);
    }
}

mod tags27 {
    use super::*;

    const GUARD: Sample = Sample::Float64(0x1234);
    const START: usize = 76;

    fn tagged(code: o::Tag, bits: u16, payload: &[u8], block: u32) -> Vec<u8> {
        let mut body = vec![0; 4];
        body.extend(block.to_be_bytes());
        body.extend(payload);
        o::form(
            *b"AIFC",
            &[
                o::chunk(*b"FVER", &o::VERSION.to_be_bytes()),
                // A contradictory Pascal description must not select the encoding.
                o::common(3, 3, bits, Some(code), b"fl32"),
                o::chunk(*b"SSND", &body),
                o::chunk(*b"ANNO", b"surplus bytes"),
            ],
        )
    }

    fn check_delivery(layout: &Layout, file: &[u8], expected: &[Sample; 9], stride: usize) {
        let bytes = 3 * stride;
        let end = START + bytes;
        for padding in [Padding::Warn, Padding::Reject] {
            for cut in 0..=bytes {
                let mut scratch = [0; 12];
                let mut r = Reader::new(layout, padding, limits(), &mut scratch).unwrap();
                let mut out = [GUARD; 18];
                let done = cut / stride;
                if cut != 0 {
                    let p = r.read(START as u64, &file[START..START + cut], false, &mut out).unwrap();
                    assert_eq!((p.consumed, p.produced, p.next_frame as usize), (cut, done, done));
                    assert!(p.warning.is_none());
                    assert_eq!(&out[..3 * done], &expected[..3 * done]);
                    assert!(out[3 * done..].iter().all(|&word| word == GUARD));
                    if cut < bytes {
                        let n = p.need.unwrap();
                        assert_eq!((n.offset, n.bytes), ((START + cut) as u64, (stride - cut % stride) as u64));
                    }
                }
                let at = START + cut;
                let p = r.read(at as u64, &file[at..], true, &mut out[3 * done..]).unwrap();
                assert_eq!((p.consumed, p.produced, p.next_frame), (bytes - cut, 3 - done, 3));
                assert!(p.need.is_none() && p.warning.is_none());
                assert_eq!(&out[..9], expected);
                assert_eq!(out[9..], [GUARD; 9]);
                assert_eq!(r.usage().inspected, bytes as u64);
                for index in [2, 0, 1, 2] {
                    let offset = START + index * stride;
                    assert_eq!(r.seek(index as u32).unwrap().next_frame as usize, index);
                    let mut frame = [GUARD; 3];
                    let step = r.read(offset as u64, &file[offset..end], false, &mut frame).unwrap();
                    assert_eq!((step.consumed, step.produced, step.next_frame as usize), (stride, 1, index + 1));
                    assert!(step.warning.is_none());
                    assert_eq!(frame, expected[3 * index..3 * index + 3]);
                }
                assert!(r.seek(4).is_err());
                assert_eq!(r.progress().next_frame, 3);
            }
        }
    }

    #[test]
    fn exact_big_endian_extension_words() {
        let cases = [
            (
                *b"in24",
                24,
                0,
                o::hex("800000 7fffff ffffff 000000 123456 edcba9 0080fe ff7f01 42a5c3"),
                [-8388608, 8388607, -1, 0, 0x123456, -0x123457, 0x80fe, -0x80ff, 0x42a5c3],
            ),
            (
                *b"in32",
                32,
                8,
                o::hex(
                    "80000000 7fffffff ffffffff 00000000 12345678 edcba987
                        0180fe02 fe7f01fd 42a5c37e deadbeef",
                ),
                [i32::MIN, i32::MAX, -1, 0, 0x12345678, -0x12345679, 0x0180fe02, -0x0180fe03, 0x42a5c37e],
            ),
        ];
        for (code, bits, block, payload, words) in cases {
            let file = tagged(code, bits, &payload, block);
            let stride = 3 * usize::from(bits / 8);
            let end = (START + 3 * stride) as u64;
            let inspector = inspect(&file).unwrap();
            let l = inspector.layout().unwrap();
            assert_eq!(l.container, Container::Aifc);
            assert_eq!(l.version, Some(o::VERSION));
            assert_eq!(l.code, Some(code));
            assert_eq!(l.encoding, Encoding::SignedBig);
            assert_eq!(u16::from(l.precision), bits);
            assert_eq!(u16::from(l.sample_bytes), bits / 8);
            assert_eq!((l.channels, l.frames, l.stride as usize), (3, 3, stride));
            assert_eq!(l.indices(), 0..3);
            assert_eq!(l.form_end, file.len() as u64);
            let sound = l.sound.as_ref().unwrap();
            assert_eq!(sound.audio, START as u64..end);
            assert_eq!(sound.block_size, block);
            if bits == 24 {
                assert_eq!(sound.pad, end..end + 1);
                assert_eq!(&file[end as usize..end as usize + 5], b"\0ANNO");
            } else {
                assert_eq!(sound.slack, end..end + 4);
                assert_eq!(&file[end as usize..end as usize + 4], &0xdeadbeef_u32.to_be_bytes());
            }
            check_delivery(l, &file, &words.map(Sample::Signed), stride);
        }
    }

    #[test]
    fn extension_width_is_mandatory() {
        for (tag, width) in [(*b"in24", 24), (*b"in32", 32)] {
            for bits in (0..=33).chain([64, u16::MAX]) {
                if bits == width {
                    continue;
                }
                let file = o::file(1, 0, bits, Some(tag), &[]);
                assert!(matches!(inspect(&file), Err(Error::Malformed { field: Field::Precision, offset: 38 })), "tag={tag:?} bits={bits}");
            }
        }
    }

    #[test]
    fn exact_identifiers_only() {
        for (bits, tags) in [
            (24, [*b"IN24", *b"In24", *b"iN24", *b"42ni", *b"42n1", *b"24in", *b"in42", *b"in16"]),
            (32, [*b"IN32", *b"In32", *b"iN32", *b"23ni", *b"23n1", *b"32in", *b"in23", *b"in64"]),
        ] {
            for tag in tags {
                let file = o::file(1, 0, bits, Some(tag), &[]);
                assert!(matches!(inspect(&file),Err(Error::UnsupportedEncoding(got)) if got==tag), "tag={tag:?}");
            }
        }
    }

    #[test]
    fn existing_nonbyte_padding_policy_stays_strict() {
        for code in [*b"NONE", *b"twos"] {
            let file = o::file(1, 2, 12, Some(code), &o::hex("fff0 fff7"));
            let inspector = inspect(&file).unwrap();
            let l = inspector.layout().unwrap();
            let mut scratch = [0; 2];
            let mut out = [GUARD; 2];
            let mut r = Reader::new(l, Padding::Reject, limits(), &mut scratch).unwrap();
            assert!(matches!(r.read(72, &file[72..], true, &mut out), Err(ReadError::Noncanonical(Location { frame: 1, channel: 0 }))));
            assert_eq!(r.progress().next_frame, 1);
            assert_eq!(out, [Sample::Signed(-1), GUARD]);
            let mut r = Reader::new(l, Padding::Warn, limits(), &mut scratch).unwrap();
            let p = r.read(72, &file[72..], true, &mut out).unwrap();
            assert!(matches!(p.warning, Some(Location { frame: 1, channel: 0 })));
            assert_eq!(out, [Sample::Signed(-1); 2]);
        }
    }
}

mod width27 {
    use super::*;

    const GUARD: Sample = Sample::Float32(0xdeadcafe);

    struct Case {
        bits: u16,
        tag: Option<[u8; 4]>,
        data: Vec<u8>,
        words: [Sample; 10],
    }

    fn cases() -> [Case; 6] {
        let i16s = [-32768, 32767, -1, 0, 1, 0x1234, -0x1235, 128, -256, 0x4567].map(Sample::Signed);
        let i32s = [i32::MIN, i32::MAX, -1, 0, 1, 0x12345678, -0x12345679, 0x0180fe02, -0x0180fe03, 0x42a5c37e].map(Sample::Signed);
        [
            Case {
                bits: 8,
                tag: None,
                data: o::hex("80 7f ff 00 01 12 ed 40 c0 56"),
                words: [-128, 127, -1, 0, 1, 18, -19, 64, -64, 86].map(Sample::Signed),
            },
            Case { bits: 16, tag: None, data: o::hex("8000 7fff ffff 0000 0001 1234 edcb 0080 ff00 4567"), words: i16s },
            Case { bits: 16, tag: Some(*b"sowt"), data: o::hex("0080 ff7f ffff 0000 0100 3412 cbed 8000 00ff 6745"), words: i16s },
            Case {
                bits: 32,
                tag: None,
                data: o::hex(
                    "80000000 7fffffff ffffffff 00000000 00000001
                             12345678 edcba987 0180fe02 fe7f01fd 42a5c37e",
                ),
                words: i32s,
            },
            Case {
                bits: 32,
                tag: Some(*b"sowt"),
                data: o::hex(
                    "00000080 ffffff7f ffffffff 00000000 01000000
                             78563412 87a9cbed 02fe8001 fd017ffe 7ec3a542",
                ),
                words: i32s,
            },
            Case {
                bits: 64,
                tag: Some(*b"fl64"),
                data: o::hex(
                    "0000000000000000 8000000000000000 0000000000000001 800fffffffffffff
                             4000000000000000 7fefffffffffffff 7ff0000000000000 fff0000000000000
                             7ff800000000cafe fff0000000000123",
                ),
                words: o::F64.map(Sample::Float64),
            },
        ]
    }

    fn run_case(case: &Case, channels: usize, layout: &Layout, cut: usize, capacity: usize, policy: Limits) {
        let base = layout.sound.as_ref().unwrap().audio.start;
        let data = &case.data;
        let stride = usize::from(case.bits / 8) * channels;
        let mut scratch = [0x5a; 16];
        let mut expected = [0x5a; 16];
        let mut at = 0;
        let mut work = 0;
        let mut requests = 0;
        {
            let mut reader = Reader::new(layout, Padding::Warn, policy, &mut scratch[..stride]).unwrap();
            while at < data.len() {
                let start = at;
                let frame = start / stride;
                let end = if start < cut { cut } else { data.len() };
                let stop = end.min((frame + capacity) * stride);
                let mut out = [GUARD; 12];
                let result = reader.read(base + start as u64, &data[start..end], end == data.len(), &mut out[..capacity * channels]);
                let mut denied = None;
                if work == policy.work {
                    denied = Some(("work", policy.work, work, work + 1));
                } else {
                    requests += 1;
                    work += 1;
                    while at < stop {
                        let staged = at % stride;
                        let take = (stop - at).min(stride - staged);
                        let next = at + take;
                        if work + take as u64 > policy.work {
                            denied = Some(("work", policy.work, work, work + take as u64));
                            break;
                        }
                        work += take as u64;
                        if next as u64 > policy.inspected {
                            denied = Some(("inspected", policy.inspected, at as u64, next as u64));
                            break;
                        }
                        expected[staged..staged + take].copy_from_slice(&data[at..next]);
                        at = next;
                    }
                }
                let progress = reader.progress();
                let count = at / stride - frame;
                assert_eq!((progress.consumed, progress.produced), (at - start, count));
                assert_eq!(progress.next_frame as usize, at / stride);
                assert!(progress.warning.is_none());
                if at == data.len() {
                    assert!(progress.need.is_none());
                } else {
                    let need = progress.need.unwrap();
                    assert_eq!(need.offset, base + at as u64);
                    assert_eq!(need.bytes, (stride - at % stride) as u64);
                }
                assert_eq!(&out[..count * channels], &case.words[frame * channels..(frame + count) * channels]);
                assert!(out[count * channels..].iter().all(|&w| w == GUARD));
                let u = reader.usage();
                assert_eq!((u.work, u.requests, u.inspected, u.skipped), (work, requests, at as u64, 0));
                if let Some(diag) = denied {
                    match result {
                        Err(ReadError::Input(Error::Limit { resource, limit, used, required })) => {
                            assert_eq!((resource, limit, used, required), diag);
                        }
                        _ => panic!("missing denial for {diag:?}"),
                    }
                    break;
                }
                let p = result.unwrap();
                assert_eq!((p.consumed, p.produced), (at - start, count));
                assert!(at > start);
            }
        }
        assert_eq!(scratch, expected, "bits={} tag={:?} channels={channels} cut={cut} at={at}", case.bits, case.tag);
    }

    #[test]
    fn contiguous_split_and_denied_fullwidth_reads() {
        for case in cases() {
            for channels in [1, 2] {
                let frames = case.words.len() / channels;
                let file = o::file(channels as u16, frames as u32, case.bits, case.tag, &case.data);
                let inspector = inspect(&file).unwrap();
                let layout = inspector.layout().unwrap();
                let stride = case.data.len() / frames;
                assert_eq!(layout.stride as usize, stride);
                assert_eq!(layout.frames as usize, frames);
                assert_eq!(layout.code, case.tag);
                assert_eq!(u16::from(layout.precision), case.bits);
                if case.tag == Some(*b"sowt") {
                    assert_eq!(layout.encoding, Encoding::SignedLittle);
                }
                for cut in 0..=case.data.len() {
                    for capacity in [1, 2, frames] {
                        run_case(&case, channels, layout, cut, capacity, limits());
                    }
                }
                for cut in [0, 1, stride, 2 * stride + 1, case.data.len() - 1] {
                    for budget in 0..=case.data.len() as u64 + 2 {
                        let mut policy = limits();
                        policy.work = budget;
                        run_case(&case, channels, layout, cut, frames, policy);
                        let mut policy = limits();
                        policy.inspected = budget;
                        run_case(&case, channels, layout, cut, frames, policy);
                    }
                }
            }
        }
    }
}
