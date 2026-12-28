#[path = "oracle/q_access.rs"]
mod q_access;
#[path = "oracle/q_adapter.rs"]
mod q_adapter;
#[path = "oracle/q_attribution.rs"]
mod q_attribution;
#[path = "oracle/q_binding.rs"]
mod q_binding;
#[path = "oracle/q_fixtures.rs"]
mod q_fixtures;
#[path = "oracle/q_model.rs"]
mod q_model;
#[path = "oracle/q_order.rs"]
mod q_order;
#[path = "oracle/q_sources.rs"]
mod q_sources;

use q_adapter::*;
use q_binding::*;
use q_fixtures::*;
use q_model::*;
use transit_audio_file_wav as wav;

#[test]
fn oracle_arithmetic_edges() {
    assert_eq!(form_end(1, MAX - 9), Some(MAX));
    assert_eq!(form_end(1, MAX - 8), None);
    assert_eq!(child_end(MAX - 10, 2), Some((MAX, MAX)));
    assert_eq!(child_end(MAX - 9, 1), None);
    assert_eq!(child_end(MAX - 8, 0), Some((MAX, MAX)));
    assert_eq!(child_end(MAX - 7, 0), None);
    assert_eq!(table_length(ESC), 51_539_607_568);
    assert_eq!(product(MAX, 2, MAX), None);
    assert_eq!(product(65_535, 1, 65_535), Some(Product::Exact(65_535)));
    assert_eq!(product(32_768, 2, 65_535), Some(Product::FieldOverflow(65_536)));
    assert_eq!(product(65_535, 65_537, ESC as u64), Some(Product::Exact(4_294_967_295)));
    assert_eq!(product(65_536, 65_536, ESC as u64), Some(Product::FieldOverflow(4_294_967_296)));
    assert_eq!(frames(MAX, 0), None);
    assert_eq!(frames(MAX, 2), Some(Frames { whole: 9_223_372_036_854_775_807, remainder: 1 }));
}

#[test]
fn oracle_representations_and_masks() {
    for bits in 1..=32 {
        let l = layout(false, 1, 1, bits, None).unwrap();
        assert_eq!(l.stored, 1 + (bits - 1) / 8);
        assert_eq!(l.valid, bits);
        assert_eq!(l.representation, if bits <= 8 { Representation::UnsignedPcm } else { Representation::SignedPcm });
    }
    assert!(layout(false, 1, 1, 0, None).is_none());
    assert!(layout(false, 1, 1, 33, None).is_none());
    assert!(layout(false, 1, 1, 20, Some(20)).is_none());
    assert!(layout(false, 1, 1, 24, Some(0)).is_none());
    assert!(layout(false, 1, 1, 24, Some(25)).is_none());
    assert!(layout(true, 1, 1, 64, Some(32)).is_none());
    assert!(layout(true, 1, 1, 64, Some(64)).is_some());
    assert!(layout(false, 65_535, 65_537, 8, None).is_some());
    assert!(layout(false, 65_535, 65_538, 8, None).is_none());
    assert_eq!(position(0, 0), None);
    assert_eq!(position(0x20025, 0), Some(0));
    assert_eq!(position(0x20025, 1), Some(2));
    assert_eq!(position(0x20025, 2), Some(5));
    assert_eq!(position(0x20025, 3), Some(17));
    assert_eq!(position(0x20025, 4), None);
}

#[test]
fn oracle_coverage_and_count_space() {
    let intervals = [40..80, 12..18, 9..14, 17..39, 81..90];
    assert_eq!(covered(9, &intervals), 39);
    let mut joined = intervals.to_vec();
    joined.push(39..40);
    assert_eq!(covered(9, &joined), 80);
    assert_eq!(proved_audio(22..47, 20), 0);
    assert_eq!(proved_audio(22..47, 37), 15);
    assert_eq!(proved_audio(22..47, 60), 25);
    assert_eq!(fact_count(Family::Rf64, ESC, Some(0)), Count::Value(0));
    assert_eq!(fact_count(Family::Rf64, ESC, Some(MAX)), Count::Value(MAX));
    assert_eq!(fact_count(Family::Bw64, ESC, Some(9)), Count::Unresolved);
    assert_eq!(fact_count(Family::Riff, ESC, None), Count::Unresolved);
    assert_eq!(fact_count(Family::Bw64, 2, Some(9)), Count::Value(2));
}

#[test]
fn oracle_assignment_and_reservation_order() {
    let a = Entry { index: 0, id: *b"p123", size: 19, at: 41 };
    let b = Entry { index: 1, id: *b"p123", size: 19, at: 53 };
    let e = [a, b];
    assert_eq!(assignment(*b"p123", &e, &[]), Assignment::Ambiguous);
    assert_eq!(assignment(*b"p123", &e, &[0]), Assignment::Unique(1));
    assert_eq!(assignment(*b"p123", &e, &[0, 1]), Assignment::Absent);
    assert_eq!(assignment(*b"P123", &e, &[]), Assignment::Absent);
    for (i, d) in ORDER.into_iter().enumerate() {
        let mut add = Meter::ZERO;
        for later in &ORDER[i..] {
            add.set(*later, 1);
        }
        assert_eq!(reserve(Meter::ZERO, add, Meter::ZERO), Reservation::Refused(Refusal { dimension: d, used: 0, additional: 1, ceiling: 0 }));
        assert_eq!(reserve(Meter::ZERO, add, add), Reservation::Admitted(add));
    }
    let used = Meter::ZERO.with(Dimension::Work, MAX);
    let add = Meter::ZERO.with(Dimension::Windows, 1).with(Dimension::Work, 1);
    assert_eq!(reserve(used, add, Meter::ZERO), Reservation::Range);
    assert_eq!(used.get(Dimension::Work), MAX);
    assert_eq!(
        Work { windows: 2, seeks: 1, examined: 4, bypassed: 9, headers: 2, entries: 3, descriptors: 7, comparisons: 8, findings: 11 }.total(),
        Some(47)
    );
}

#[test]
fn oracle_cursor_algebra() {
    let s = Selection::new(13, 6, 73, 73, 25, 67).unwrap();
    assert_eq!((s.first, s.end), (2, 9));
    let c = Cursor::begin(s);
    for split in 1..6 {
        let a = c.take(25, 7, 7, split).unwrap();
        assert_eq!(a.delivered, 0);
        assert_eq!(a.after.pending, split as u16);
        let b = a.after.take(25 + split, 7, 2, 100).unwrap();
        assert_eq!(b.staged, Some(25..31));
        assert_eq!(b.direct, Some(31..37));
        assert_eq!(b.consumed, 12 - split);
        assert_eq!(b.after.next, 4);
        assert_eq!(a.after.seek(2).unwrap().1, split);
        assert_eq!(a.after.seek(9).unwrap().1, 42 - split);
        assert_eq!(a.after.seek(10), Err(Fault::PastEnd));
    }
    assert_eq!(s.request(2, MAX), Err(Fault::Range));
    assert_eq!(s.request(9, 1), Err(Fault::PastEnd));
    assert_eq!(s.request(9, 0), Ok(()));
    assert_eq!(Selection::new(13, 6, 73, 73, 14, 19), Err(Fault::Misaligned));
    assert_eq!(Selection::new(13, 6, 73, 60, 19, 67), Err(Fault::Outside));
    assert_eq!(Selection::new(13, 6, 73, 73, 31, 25), Err(Fault::Reversed));
}

#[test]
fn synthetic_wire_coordinates() {
    let f = decorated();
    assert_eq!(f.base, 101);
    assert_eq!(f.end(), 193);
    assert_eq!(f.audio(), 167..172);
    assert_eq!(f.chunks[0].header, 113..121);
    assert_eq!(f.chunks[0].pad, Some(124..125));
    assert_eq!(f.chunks[2].occurrence, 1);
    assert_eq!(f.chunks[4].header, 173..181);
    assert_eq!(f.chunks[5].occurrence, 2);
    assert_eq!(f.wire(172..173), &[0x9b]);
    assert_eq!(&f.bytes[4..8], &84u32.to_le_bytes());
    let e = extended(Family::Rf64, 3, &[(*b"q123", 3)], &[(*b"q123", vec![1, 2, 3])], Some(ESC));
    assert_eq!(e.chunks[0].payload, 37..77);
    assert_eq!(e.chunks[3].origin, Origin::Table { index: 0, offset: 69 });
    assert_eq!(e.chunks[4].origin, Origin::Dedicated(45));
    assert_eq!(e.audio().end - e.audio().start, 12);
    for n in [ESC as u64 - 1, ESC as u64, ESC as u64 + 1, 1u64 << 40] {
        let s = Sparse::extended(31, n);
        assert_eq!(s.audio, 111..111 + n);
        assert_eq!(s.end, 121 + n + (n & 1));
        assert!(s.segments.iter().map(|s| s.bytes.len()).sum::<usize>() <= 91);
    }
}

#[test]
fn synthetic_refill_partition() {
    for channels in [1u64, 2, 16, 17, 64] {
        let per_call = SAMPLE_CEILING / channels;
        let mut remaining = REFILL;
        let mut calls = 0;
        let mut total = 0;
        while remaining > 0 {
            let n = remaining.min(per_call);
            assert!(n > 0 && n * channels <= SAMPLE_CEILING);
            calls += 1;
            total += n;
            remaining -= n;
        }
        assert_eq!(total, REFILL);
        assert_eq!(calls, REFILL.div_ceil(per_call));
        if channels == 17 {
            assert_eq!((per_call, calls), (61_680, 2));
        }
        if channels == 64 {
            assert_eq!((per_call, calls), (16_384, 4));
        }
    }
}

fn invariants(r: &Snapshot) {
    assert_eq!(r.input_error, None);
    assert_eq!(r.total, r.omitted.checked_add(r.findings.len() as u64).unwrap());
    assert_eq!(r.total, r.usage.get(Dimension::Findings));
    if r.clean {
        assert_eq!(r.status, Status::Complete);
        assert_eq!(r.total, 0);
        assert_eq!(r.evidence.scope, "Finished");
        assert!(r.evidence.end.is_some());
    }
    if let Status::Refused(x) = &r.status {
        assert!(x.additional > 0);
        assert!(x.used.checked_add(x.additional).unwrap() > x.ceiling);
        if !x.storage {
            assert_eq!(x.used, r.usage.get(x.dimension));
        }
        assert!(!r.clean);
    }
    let lower = [Dimension::Windows, Dimension::Examined, Dimension::Bypassed, Dimension::Findings]
        .into_iter()
        .try_fold(0u64, |sum, d| sum.checked_add(r.usage.get(d)))
        .unwrap();
    assert!(r.usage.get(Dimension::Work) >= lower);
}

fn same_semantics(a: &Snapshot, b: &Snapshot) {
    assert_eq!(a.evidence, b.evidence);
    assert_eq!(a.status, b.status);
    assert_eq!(a.findings, b.findings);
    assert_eq!(a.omitted, b.omitted);
    assert_eq!(a.total, b.total);
    assert_eq!(a.clean, b.clean);
    assert_eq!(a.input_error, b.input_error);
}

fn schedules(f: &Image) {
    let reference = inspect(&Plan::dense(f));
    invariants(&reference);
    for cut in f.base..=f.end() {
        let mut p = Plan::dense(f);
        p.windows = Some(cuts(f.base, f.end(), cut));
        let r = inspect(&p);
        invariants(&r);
        same_semantics(&reference, &r);
    }
    for step in [1, 2, 3, 5, 7, 11, 19] {
        let mut p = Plan::dense(f);
        p.windows = Some(schedule(f.base, f.end(), step));
        let r = inspect(&p);
        invariants(&r);
        same_semantics(&reference, &r);
    }
}

fn prefixes(plan: &Plan<'_>) {
    let full = inspect(plan);
    invariants(&full);
    assert_eq!(full.omitted, 0);
    assert!(full.total > 0);
    for capacity in 0..=full.findings.len() + 2 {
        let mut p = plan.clone();
        p.findings = capacity;
        let r = inspect(&p);
        invariants(&r);
        let n = capacity.min(full.findings.len());
        assert_eq!(r.findings, full.findings[..n]);
        assert_eq!(r.omitted, full.total - n as u64);
        assert_eq!(r.total, full.total);
        assert_eq!(r.status, full.status);
        assert_eq!(r.evidence, full.evidence);
        assert_eq!(r.usage, full.usage);
        assert_eq!(r.needs, full.needs);
        assert_eq!(r.submitted, full.submitted);
        assert!(!r.clean);
    }
}

fn raw(r: &Snapshot, at: u64, bytes: &[u8]) {
    assert!(r.evidence.records.iter().flat_map(|d| &d.fields).any(|f| f.at == at && f.bytes == bytes), "missing raw format field at {at}");
}

fn compare_layout(actual: &ObservedLayout, expected: Layout) {
    assert_eq!(actual.representation, expected.representation);
    assert_eq!(actual.channels, expected.channels);
    assert_eq!(actual.rate, expected.rate);
    assert_eq!(actual.stored, expected.stored);
    assert_eq!(actual.valid, expected.valid);
    assert_eq!(actual.stride, expected.stride);
    let mask = actual.mask.unwrap_or(0);
    for channel in 0..expected.channels {
        assert_eq!(actual.positions[channel as usize], position(mask, channel));
    }
}

fn clean_image(f: &Image, l: Layout) -> Snapshot {
    let r = inspect(&Plan::guarded(f));
    invariants(&r);
    assert_eq!(r.status, Status::Complete);
    assert!(r.clean, "{:?}", r.findings);
    let e = &r.evidence;
    assert_eq!(e.revision, REVISION);
    assert_eq!(e.family, Some((f.base, f.family.id())));
    assert_eq!(e.form_type, Some((f.base + 8, *b"WAVE")));
    assert_eq!(e.form, Some(f.base..f.end()));
    assert_eq!(e.covered, f.base..f.end());
    assert_eq!(e.records.len(), f.chunks.len());
    compare_layout(e.layout.as_ref().unwrap(), l);
    let a = f.audio();
    assert_eq!(e.audio, Some(a.clone()));
    assert_eq!(e.proved_audio, Some(a.clone()));
    let n = frames(a.end - a.start, l.stride);
    assert_eq!(e.declared_frames, n);
    assert_eq!(e.proved_frames, n);
    for (got, expected) in e.records.iter().zip(&f.chunks) {
        assert_eq!(got.id, expected.id);
        assert_eq!(got.occurrence, expected.occurrence);
        assert_eq!(got.header, expected.header);
        assert_eq!(got.inline, Some((expected.header.start + 4, expected.raw)));
        assert_eq!(got.payload.as_ref(), Some(&expected.payload));
        assert_eq!(got.proved.as_ref(), Some(&expected.payload));
        assert_eq!(got.pad, expected.pad);
        assert_eq!(got.size, Some((expected.payload.end - expected.payload.start, expected.origin.clone(),)));
        if let Some(pad) = &expected.pad {
            assert!(got.pad_proved);
            if let Some(v) = got.pad_value {
                assert_eq!(f.wire(pad.clone()), &[v]);
            }
        }
        if got.id == *b"fmt " {
            raw(&r, expected.payload.start + 8, &l.byte_rate.to_le_bytes());
        }
    }
    for n in &r.needs {
        if let InputNeed::Bytes(request) = n {
            assert!(!intersects(request, &a));
        }
    }
    for supplied in &r.submitted {
        assert!(!intersects(supplied, &a));
    }
    r
}

#[test]
fn inspection_formats_and_locations() {
    let f = decorated();
    let r = clean_image(&f, layout(false, 1, 32_000, 8, None).unwrap());
    assert_eq!(r.evidence.inline, Some((105, 84)));
    assert_eq!(r.evidence.size, Some((84, Origin::Inline(105))));
    assert_eq!(r.record(*b"smpl", 0).opaque, Some(181..184));
    assert_eq!(r.record(*b"J!01", 0).opaque, Some(121..124));
    assert_eq!(r.record(*b"J!01", 1).opaque, Some(157..159));
    assert_eq!(r.record(*b"J!01", 2).opaque, Some(193..193));
    assert_eq!(r.usage.get(Dimension::Metadata), 8);
    schedules(&f);

    for bits in 1..=32 {
        let f = pcm(3, 3, bits, 5);
        clean_image(&f, layout(false, 3, 48_000, bits, None).unwrap());
    }

    for width in [8, 16, 24, 32] {
        for valid in [1, width] {
            for mask in [0, 1, 0x20025, 0x3ffff] {
                let fmt = extensible(3, 11_025, width, valid, mask, PCM);
                let f = simple(1, fmt, &samples(3 * usize::from(width / 8)), None);
                let r = clean_image(&f, layout(false, 3, 11_025, width, Some(valid)).unwrap());
                assert_eq!(r.evidence.layout.as_ref().unwrap().mask, Some(mask));
                raw(&r, f.base + 44, &PCM);
            }
        }
    }

    for width in [32, 64] {
        for ext in [false, true] {
            let fmt = if ext { extensible(1, 96_000, width, width, 0, FLOAT) } else { basic(3, 1, 96_000, width) };
            let patterns = [0x00, 0x00, 0xc0, 0x7f, 0x00, 0x00, 0x80, 0xff, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf8, 0x7f];
            let f = simple(5, fmt, &patterns, Some(128 / u32::from(width)));
            clean_image(&f, layout(true, 1, 96_000, width, ext.then_some(width)).unwrap());
            schedules(&f);
        }
    }

    let f = pcm(7, 2, 16, 0);
    clean_image(&f, layout(false, 2, 48_000, 16, None).unwrap());
    let f = simple(1, basic(1, 65_535, 65_537, 8), &[], None);
    clean_image(&f, layout(false, 65_535, 65_537, 8, None).unwrap());
}

#[test]
fn malformed_outer_and_child_boundaries() {
    let base = 9;
    let original = pcm(base, 2, 16, 3);
    for (at, id, why) in [(0, *b"RIFX", "Family"), (8, *b"wave", "FormType")] {
        let mut f = original.clone();
        f.bytes[at..at + 4].copy_from_slice(&id);
        let r = inspect(&Plan::dense(&f));
        r.require(why);
        let x = r.finding(why);
        assert_eq!(x.at, base + at as u64);
        assert_eq!(x.observed, ObservedValue::Id(id));
        if at == 0 {
            assert_eq!(r.evidence.family, Some((base, id)));
        } else {
            assert_eq!(r.evidence.form_type, Some((base + 8, id)));
        }
    }
    for (at, n, why) in [(4, 3, "SmallForm"), (4, ESC, "RiffFormEscape"), (16, ESC, "RiffChildEscape"), (40, 13, "ChildOverrun")] {
        let mut f = original.clone();
        u32_at(&mut f.bytes, at, n);
        let r = inspect(&Plan::dense(&f));
        r.require(why);
        if at == 4 {
            assert_eq!(r.evidence.inline, Some((base + 4, n)));
        } else {
            assert!(r.evidence.records.iter().any(|d| d.inline == Some((base + at as u64, n))));
        }
        assert!(!r.clean);
    }
    for n in 1..=7 {
        let mut f = original.clone();
        f.bytes.extend_from_slice(&[0x91; 7][..n]);
        f.finish();
        let r = inspect(&Plan::dense(&f));
        r.require("ShortHeader");
        assert_eq!(r.evidence.records.len(), 2);
    }
    let mut f = pcm(1, 1, 8, 3);
    f.bytes.pop();
    f.finish();
    inspect(&Plan::dense(&f)).require("MissingPad");
}

#[test]
fn malformed_format_fields_and_subtypes() {
    let base = 9;
    for n in 0..16 {
        let fmt = basic(1, 2, 48_000, 16);
        let f = simple(base, fmt[..n].to_vec(), &[], None);
        inspect(&Plan::dense(&f)).require("ShortFormat");
    }
    let mut fmt = basic(1, 1, 1, 8);
    fmt.push(7);
    let f = simple(base, fmt.clone(), &[], None);
    inspect(&Plan::dense(&f)).require("PartialExtension");
    fmt.push(0);
    let f = simple(base, fmt, &[], None);
    inspect(&Plan::dense(&f)).require("ExtensionOverrun");

    for n in [16, 18, 19, 22, 39] {
        let mut fmt = extensible(1, 8_000, 24, 18, 0, PCM);
        fmt.truncate(n);
        let f = simple(base, fmt, &[], None);
        inspect(&Plan::dense(&f)).require("ShortExtensible");
    }
    for extension in [0u16, 1, 21] {
        let mut fmt = extensible(1, 8_000, 24, 18, 0, PCM);
        u16_at(&mut fmt, 16, extension);
        let f = simple(base, fmt, &[], None);
        inspect(&Plan::dense(&f)).require("ShortExtensibleExtension");
    }
    for tag in [2, 7, 0x8123, 0xfffd, 0xffff] {
        let f = simple(base, basic(tag, 2, 1, 16), &samples(7), Some(1));
        let r = inspect(&Plan::dense(&f));
        r.require("UnsupportedTag");
        raw(&r, base + 20, &tag.to_le_bytes());
        assert_eq!(r.finding("UnsupportedTag").observed, ObservedValue::Number(u64::from(tag)));
        assert!(r.evidence.declared_frames.is_none());
        r.forbid("IncompleteFrame");
    }
    for subtype in [PCM, FLOAT] {
        for index in 0..16 {
            let mut changed = subtype;
            changed[index] ^= 0x80;
            let f = simple(base, extensible(1, 8_000, 32, 32, 0, changed), &samples(4), Some(1));
            let r = inspect(&Plan::dense(&f));
            r.require("UnsupportedSubtype");
            raw(&r, base + 44, &changed);
            assert_eq!(r.finding("UnsupportedSubtype").observed, ObservedValue::Subtype(changed));
            r.forbid("ShortExtensible");
        }
    }
    for (offset, why) in [(2, "ZeroChannels"), (4, "ZeroRate"), (12, "ZeroAlignment"), (14, "ZeroWidth")] {
        let mut fmt = basic(1, 2, 12_000, 16);
        if offset == 4 {
            u32_at(&mut fmt, offset, 0);
        } else {
            u16_at(&mut fmt, offset, 0);
        }
        let f = simple(base, fmt, &[], None);
        let r = inspect(&Plan::dense(&f));
        r.require(why);
        assert_eq!(r.finding(why).at, base + 20 + offset as u64);
    }
    for (fmt, why) in [
        (basic(1, 32_768, 1, 16), "AlignmentOverflow"),
        (basic(1, 2, 0x8000_0000, 8), "ByteRateOverflow"),
        (basic(1, 1, 1, 33), "UnsupportedWidth"),
        (basic(3, 1, 1, 16), "UnsupportedWidth"),
        (extensible(1, 1, 24, 0, 0, PCM), "InvalidPrecision"),
        (extensible(1, 1, 24, 25, 0, PCM), "InvalidPrecision"),
        (extensible(1, 1, 32, 24, 0, FLOAT), "InvalidPrecision"),
        (extensible(2, 1, 16, 16, 1 << 18, PCM), "MaskRange"),
    ] {
        let f = simple(base, fmt, &[], Some(0));
        inspect(&Plan::dense(&f)).require(why);
    }

    let mut fmt = basic(1, 2, 48_000, 16);
    u32_at(&mut fmt, 8, 191_999);
    u16_at(&mut fmt, 12, 3);
    let f = simple(base, fmt, &[], None);
    let r = inspect(&Plan::dense(&f));
    for (why, offset, observed, required) in [("ByteRateMismatch", 28, 191_999, 192_000), ("AlignmentMismatch", 32, 3, 4)] {
        let x = r.finding(why);
        assert_eq!(x.at, base + offset);
        assert_eq!(x.observed, ObservedValue::Number(observed));
        assert_eq!(x.required, ObservedValue::Number(required));
    }
    let ordered = r.findings.iter().filter(|x| matches!(x.reason, "ByteRateMismatch" | "AlignmentMismatch")).map(|x| x.reason).collect::<Vec<_>>();
    assert_eq!(ordered, ["ByteRateMismatch", "AlignmentMismatch"]);
    prefixes(&Plan::dense(&f));
    schedules(&f);

    let f = simple(base, basic(1, 2, 48_000, 16), &samples(11), None);
    let r = inspect(&Plan::dense(&f));
    r.require("IncompleteFrame");
    assert_eq!(r.evidence.declared_frames, Some(Frames { whole: 2, remainder: 3 }));
    assert_eq!(r.evidence.proved_frames, r.evidence.declared_frames);
}

#[test]
fn children_and_counts() {
    let mut empty = Image::new(1, Family::Riff);
    empty.finish();
    let r = inspect(&Plan::dense(&empty));
    assert_eq!(r.status, Status::Complete);
    assert_eq!(r.findings.iter().map(|x| x.reason).collect::<Vec<_>>(), ["MissingFormat", "MissingData"]);
    prefixes(&Plan::dense(&empty));

    let mut f = Image::new(1, Family::Riff);
    f.push(*b"data", &[], 0);
    f.push(*b"fmt ", &basic(1, 1, 1, 8), 0);
    f.push(*b"fmt ", &basic(1, 1, 1, 8), 0);
    f.push(*b"data", &[], 0);
    f.push(*b"LIST", b"wavl", 0);
    f.push(*b"fact", &[1, 2, 3], 0);
    f.push(*b"fact", &fact(0), 0);
    f.finish();
    let r = inspect(&Plan::dense(&f));
    for why in ["Reversed", "RepeatedFormat", "RepeatedData", "Segmented", "ShortFact", "RepeatedFact"] {
        r.require(why);
    }
    assert_eq!(r.finding("RepeatedFormat").occurrence, Some(1));
    assert_eq!(r.finding("RepeatedData").occurrence, Some(1));
    assert_eq!(r.finding("RepeatedFact").occurrence, Some(1));
    assert_eq!(r.record(*b"LIST", 0).list_type, Some((f.chunks[4].payload.start, *b"wavl")));
    prefixes(&Plan::dense(&f));
    schedules(&f);

    let mut f = Image::new(1, Family::Riff);
    f.push(*b"fmt\0", &basic(1, 1, 1, 8), 0);
    f.push(*b"data", &[], 0);
    f.finish();
    inspect(&Plan::dense(&f)).require("MissingFormat");

    let f = simple(1, basic(3, 1, 8_000, 32), &samples(8), None);
    inspect(&Plan::dense(&f)).require("MissingFloatFact");
    let f = simple(1, basic(3, 1, 8_000, 32), &samples(8), Some(3));
    inspect(&Plan::dense(&f)).require("FactFrames");
    let f = simple(1, basic(1, 1, 8_000, 8), &samples(2), Some(ESC));
    inspect(&Plan::dense(&f)).require("UnresolvedFact");
}

#[test]
fn extended_sizes_and_count_space() {
    let l = layout(false, 2, 8_000, 16, None).unwrap();
    let id = *b"Qz9!";
    for family in [Family::Rf64, Family::Bw64] {
        let f = extended(family, 3, &[(id, 3)], &[(id, vec![8, 4, 2])], None);
        let r = clean_image(&f, l);
        let e = &r.evidence;
        assert_eq!(e.inline, Some((f.base + 4, ESC)));
        assert_eq!(e.size, Some((f.end() - f.base - 8, Origin::Dedicated(f.base + 20),)));
        assert_eq!(e.extended.form, Some((f.base + 20, f.end() - f.base - 8)));
        assert_eq!(e.extended.data, Some((f.base + 28, 12)));
        assert_eq!(e.extended.entries, Some((f.base + 44, 1)));
        assert_eq!(e.extended.count, (family == Family::Rf64).then_some((f.base + 36, 3)));
        if family == Family::Bw64 {
            assert_eq!(e.extended.reserved, Some(f.base + 36..f.base + 44));
        }
        assert_eq!(e.entries.len(), 1);
        assert_eq!(e.entries[0].index, 0);
        assert_eq!(e.entries[0].id, (f.base + 48, id));
        assert_eq!(e.entries[0].size, Some((f.base + 52, 3)));
        assert!(e.entries[0].assigned.is_some());
        schedules(&f);

        let f = extended(family, 7, &[], &[], None);
        let r = inspect(&Plan::guarded(&f));
        if family == Family::Rf64 {
            r.require("ExtendedFrames");
            assert_eq!(r.evidence.extended.count, Some((f.base + 36, 7)));
        } else {
            assert!(r.clean);
            assert_eq!(r.evidence.extended.count, None);
        }

        let f = extended(family, 3, &[], &[], Some(ESC));
        let r = inspect(&Plan::guarded(&f));
        let fact = r.record(*b"fact", 0);
        assert_eq!(fact.fact, Some((f.chunks[2].payload.start, ESC)));
        if family == Family::Rf64 {
            assert!(r.clean);
            assert_eq!(fact.fact_resolved, Some(3));
        } else {
            r.require("UnresolvedFact");
            assert_eq!(fact.fact_resolved, None);
        }

        let mut f = extended(family, 3, &[], &[], None);
        let size = (f.bytes.len() - 8) as u32;
        u32_at(&mut f.bytes, 4, size);
        let data_size = f.relative(f.audio().start - 4);
        u32_at(&mut f.bytes, data_size, 12);
        let r = inspect(&Plan::dense(&f));
        r.require("OuterMarker");
        r.require("DataMarker");
        r.forbid("FormConflict");
        r.forbid("DataConflict");
        assert_eq!(r.evidence.form, Some(f.base..f.end()));
        assert_eq!(r.evidence.size, Some((u64::from(size), Origin::Inline(f.base + 4))));
        u64_at(&mut f.bytes, 20, u64::from(size) + 10);
        u64_at(&mut f.bytes, 28, 200);
        let r = inspect(&Plan::dense(&f));
        r.require("OuterMarker");
        r.require("DataMarker");
        r.require("FormConflict");
        r.require("DataConflict");
        assert_eq!(r.evidence.form, Some(f.base..f.end()));
        assert_eq!(r.evidence.audio, Some(f.audio()));
        assert_eq!(r.record(*b"data", 0).size, Some((12, Origin::Inline(f.audio().start - 4))));
        prefixes(&Plan::dense(&f));
    }

    let f = extended(Family::Rf64, 0, &[], &[], Some(ESC));
    let r = inspect(&Plan::dense(&f));
    assert_eq!(r.evidence.extended.count, Some((f.base + 36, 0)));
    assert_eq!(r.record(*b"fact", 0).fact_resolved, Some(0));
    r.require("ExtendedFrames");
    r.require("FactFrames");

    let f = extended(Family::Rf64, 7, &[], &[], Some(4));
    let r = inspect(&Plan::dense(&f));
    r.require("CountConflict");
    r.require("FactFrames");
    r.require("ExtendedFrames");
    prefixes(&Plan::dense(&f));

    let mut f = extended(Family::Bw64, 3, &[], &[], Some(3));
    let fmt = f.relative(f.chunks[1].payload.start);
    f.bytes[fmt..fmt + 16].copy_from_slice(&basic(3, 1, 8_000, 32));
    inspect(&Plan::dense(&f)).require("Bw64Representation");
}

#[test]
fn extended_table_boundaries() {
    let id = *b"Qz9!";
    for sizes in [vec![], vec![3, 3], vec![3, 4]] {
        let entries = sizes.iter().map(|n| (id, *n)).collect::<Vec<_>>();
        let f = extended(Family::Rf64, 3, &entries, &[(id, vec![1, 2, 3])], None);
        let r = inspect(&Plan::dense(&f));
        r.require(if sizes.is_empty() { "UnresolvedSize" } else { "AmbiguousSize" });
        assert_eq!(r.status, Status::Unresolved);
        r.forbid("MissingData");
        r.forbid("UnusedEntry");
        assert!(r.evidence.audio.is_none());
        assert!(r.evidence.entries.iter().all(|x| x.assigned.is_none()));
        schedules(&f);
    }

    let f = extended(Family::Rf64, 3, &[(id, 3)], &[(id, vec![1, 2, 3]), (id, vec![4, 5, 6])], None);
    let r = inspect(&Plan::dense(&f));
    r.require("UnresolvedSize");
    assert_eq!(r.status, Status::Unresolved);
    assert!(r.evidence.entries[0].assigned.is_some());
    r.forbid("UnusedEntry");

    let f = extended(Family::Rf64, 3, &[(id, 3)], &[], None);
    let r = inspect(&Plan::dense(&f));
    r.require("UnusedEntry");
    assert_eq!(r.status, Status::Complete);
    assert_eq!(r.evidence.entries[0].assigned, None);

    let mut f = extended(Family::Rf64, 3, &[], &[], None);
    u32_at(&mut f.bytes, 44, ESC);
    let r = inspect(&Plan::dense(&f));
    r.require("Ds64Length");
    assert!(r.evidence.entries.is_empty());
    assert_eq!(r.evidence.extended.entries, Some((f.base + 44, ESC)));

    let mut f = extended(Family::Rf64, 3, &[], &[], None);
    u32_at(&mut f.bytes, 16, 27);
    inspect(&Plan::dense(&f)).require("ShortDs64");

    let mut f = extended(Family::Rf64, 3, &[], &[], None);
    u32_at(&mut f.bytes, 16, ESC);
    let r = inspect(&Plan::dense(&f));
    r.require("Ds64Escape");
    assert!(!r.clean);

    for mode in 0..3 {
        let mut f = Image::new(1, Family::Rf64);
        let ds = ds_payload(0, 0, 0, &[]);
        if mode == 2 {
            f.push(*b"ds64", &ds, 0);
        }
        f.push(*b"fmt ", &basic(1, 1, 1, 8), 0);
        if mode != 0 {
            f.push(*b"ds64", &ds, 0);
        }
        f.push(*b"data", &[], 0);
        f.finish();
        let r = inspect(&Plan::dense(&f));
        r.require(["MissingDs64", "LateDs64", "RepeatedDs64"][mode]);
    }
}

#[test]
fn confirmed_and_unknown_extent() {
    let f = decorated();
    let a = f.audio();
    for n in 0..=a.end - a.start {
        let mut p = Plan::dense(&f);
        p.end = Some(a.start + n);
        let r = inspect(&p);
        r.require("FormPastEnd");
        assert_eq!(r.evidence.declared_frames, frames(5, 1));
        assert_eq!(r.evidence.proved_frames, frames(n, 1));
        assert_eq!(r.evidence.proved_audio, Some(a.start..a.start + n));
        assert!(!r.clean);
        r.forbid("MissingData");
        if n < 5 {
            r.require("TruncatedPayload");
        } else {
            r.require("TruncatedPad");
        }
    }

    let f2 = pcm(3, 2, 24, 5);
    let audio = f2.audio();
    for n in 0..=30 {
        let mut p = Plan::dense(&f2);
        p.end = Some(audio.start + n);
        let r = inspect(&p);
        assert_eq!(r.evidence.declared_frames, frames(30, 6));
        assert_eq!(r.evidence.proved_frames, frames(n, 6));
        assert_eq!(r.evidence.proved_audio, Some(audio.start..audio.start + n));
    }

    let mut p = Plan::dense(&f);
    p.end = None;
    p.windows = Some(vec![f.base..a.start, a.end..f.end()]);
    let r = inspect(&p);
    assert!(!r.clean);
    assert_eq!(r.evidence.covered.end, a.start);
    assert!(matches!(r.status, Status::Need(_) | Status::Partial));
    r.forbid("TruncatedPayload");
    r.forbid("MissingPad");

    p.confirmations = std::iter::once(a.clone()).collect();
    let r = inspect(&p);
    assert_eq!(r.evidence.covered.end, f.end());
    assert!(!r.clean);
    assert_eq!(r.evidence.proved_audio, Some(a.clone()));
    assert!(matches!(r.status, Status::Need(InputNeed::End(_)) | Status::Partial));

    with_inspector(&p, |i| {
        let before = drive(i, &p);
        assert!(!before.clean);
        let result = i.declare_end(wav::Revision(REVISION), f.end()).map_err(input_error).expect("explicit end");
        let after = snapshot(i);
        assert_eq!(status(&result), after.status);
        assert_eq!(after.status, Status::Complete);
        assert!(after.clean);
    });

    for n in 1..12 {
        let mut p = Plan::dense(&f);
        p.end = None;
        p.windows = Some(std::iter::once(f.base..f.base + n).collect());
        let r = inspect(&p);
        assert!(!r.clean);
        assert!(matches!(r.status, Status::Need(_) | Status::Partial));
        r.forbid("MissingFormat");
        r.forbid("MissingData");
        for why in ["TruncatedFamily", "TruncatedFormSize", "TruncatedType"] {
            r.forbid(why);
        }
        if let Status::Need(InputNeed::Bytes(x)) = r.status {
            assert_eq!(x.start, f.base + n);
            assert!(x.end > x.start);
        }
    }

    for n in 0..12 {
        let mut p = Plan::dense(&f);
        p.end = Some(f.base + n);
        let r = inspect(&p);
        let reason = match n {
            0..=3 => "TruncatedFamily",
            4..=7 => "TruncatedFormSize",
            _ => "TruncatedType",
        };
        r.require(reason);
        assert!(!r.clean);
    }
}

#[test]
fn independent_declared_and_confirmed_sizes() {
    let original = pcm(3, 1, 8, 8);
    let a = original.audio();
    for declared in [0u32, 2, 4, 6, 8] {
        for confirmed in [0u64, 1, 2, 5, 8] {
            let mut f = original.clone();
            u32_at(&mut f.bytes, 40, declared);
            u32_at(&mut f.bytes, 4, 36 + declared);
            let mut p = Plan::dense(&f);
            p.end = Some(a.start + confirmed);
            let r = inspect(&p);
            let proved = u64::from(declared).min(confirmed);
            assert_eq!(r.evidence.audio, Some(a.start..a.start + u64::from(declared)));
            assert_eq!(r.evidence.proved_audio, Some(a.start..a.start + proved));
            assert_eq!(r.evidence.declared_frames, frames(u64::from(declared), 1));
            assert_eq!(r.evidence.proved_frames, frames(proved, 1));
            match confirmed.cmp(&u64::from(declared)) {
                core::cmp::Ordering::Less => r.require("FormPastEnd"),
                core::cmp::Ordering::Greater => r.require("Trailer"),
                core::cmp::Ordering::Equal => assert!(r.clean),
            }
        }
    }
}

#[test]
fn interruptions_and_input_errors() {
    let f = decorated();
    for mode in [Interruption::Cancel, Interruption::Io, Interruption::Stale] {
        let mut p = Plan::dense(&f);
        p.interruption = Some((f.base + 4, mode));
        let r = inspect(&p);
        assert!(!r.clean);
        assert_eq!(r.evidence.family, Some((f.base, *b"RIFF")));
        match mode {
            Interruption::Cancel => assert_eq!(r.status, Status::Cancelled),
            Interruption::Io => {
                assert!(matches!(r.status, Status::Io | Status::PromisedBytes));
            }
            Interruption::Stale => {
                assert_eq!(r.input_error, Some(SubmissionError::Stale));
            }
        }
    }

    let mut p = Plan::dense(&f);
    p.end = None;
    p.interruption = Some((f.base + 4, Interruption::Io));
    let unknown = inspect(&p);
    assert_eq!(unknown.status, Status::Io);

    let mut p = Plan::dense(&f);
    p.interruption = Some((f.base + 4, Interruption::Io));
    let promised = inspect(&p);
    assert_eq!(promised.status, Status::PromisedBytes);

    let p = Plan::dense(&f);
    with_inspector(&p, |i| {
        let before = snapshot(i);
        let bad = i.submit(wav::Window { revision: wav::Revision(REVISION), at: f.base + 1, bytes: &f.bytes[1..2] }).map_err(input_error);
        assert!(matches!(bad, Err(SubmissionError::WrongWindow(_))));
        let after = snapshot(i);
        assert_eq!(before.evidence, after.evidence);
        let stale = i.cancel(wav::Revision(REVISION ^ 1)).map_err(input_error);
        assert!(matches!(stale, Err(SubmissionError::Stale)));
        let after = snapshot(i);
        assert_eq!(before.evidence, after.evidence);
    });
}

#[test]
fn trailer_sparse_and_address_overflow() {
    let f = decorated();
    let before = inspect(&Plan::guarded(&f));
    let mut trailer = f.clone();
    trailer.bytes.extend_from_slice(&samples(77));
    let after = inspect(&Plan::guarded(&trailer));
    after.require("Trailer");
    assert_eq!(after.evidence.form, Some(f.base..f.end()));
    assert_eq!(after.evidence.trailer, Some(f.end()..trailer.end()));
    assert_eq!(before.usage.get(Dimension::Examined), after.usage.get(Dimension::Examined));
    for x in after.submitted {
        assert!(x.end <= f.end());
    }

    for n in [ESC as u64 - 1, ESC as u64, ESC as u64 + 1, 1u64 << 40] {
        let sparse = Sparse::extended(31, n);
        let r = inspect(&Plan::sparse(&sparse));
        invariants(&r);
        assert!(r.clean, "{:?}", r.findings);
        assert_eq!(r.evidence.audio, Some(sparse.audio.clone()));
        assert_eq!(r.evidence.declared_frames, frames(n, 1));
        let late = r.evidence.records.last().unwrap();
        assert_eq!(late.id, *b"late");
        assert_eq!(late.header.start, sparse.audio.end + (n & 1));
        assert_eq!(late.payload.as_ref().unwrap().end, sparse.end);
        assert!(r.usage.get(Dimension::Bypassed) >= n);
        for x in r.submitted {
            assert!(!intersects(&x, &sparse.audio));
        }
    }

    let mut f = pcm(0, 1, 8, 0);
    f.base = MAX - f.bytes.len() as u64;
    let r = inspect(&Plan::dense(&f));
    assert_eq!(r.evidence.form, Some(f.base..MAX));
    u32_at(&mut f.bytes, 4, 37);
    let r = inspect(&Plan::dense(&f));
    assert_eq!(r.status, Status::Arithmetic(ArithmeticKind::Address));

    let mut f = extended(Family::Rf64, 3, &[], &[], None);
    u64_at(&mut f.bytes, 20, MAX);
    let r = inspect(&Plan::dense(&f));
    assert_eq!(r.status, Status::Arithmetic(ArithmeticKind::Address));
}

#[test]
fn inspection_resource_boundaries() {
    let id = *b"Qz9!";
    let mut f = extended(Family::Rf64, 7, &[(id, 3)], &[(id, vec![9, 8, 7])], Some(4));
    let hdr = f.relative(f.chunks[1].payload.start);
    u32_at(&mut f.bytes, hdr + 8, 123);
    let plan = Plan::guarded(&f);
    let baseline = inspect(&plan);
    invariants(&baseline);
    assert_eq!(baseline.status, Status::Complete);
    assert!(baseline.total > 0);
    assert_eq!(baseline.usage.get(Dimension::Metadata), 3);
    assert_eq!(baseline.usage.get(Dimension::Entries), 1);
    assert_eq!(baseline.usage.get(Dimension::Chunks), f.chunks.len() as u64);
    assert_eq!(baseline.usage.get(Dimension::Descriptors), f.chunks.len() as u64);

    for d in INSPECTION {
        let required = baseline.usage.get(d);
        let mut exact = plan.clone();
        exact.limits.set(d, required);
        let e = inspect(&exact);
        same_semantics(&baseline, &e);
        if required == 0 {
            continue;
        }
        exact.limits.set(d, required - 1);
        let short = inspect(&exact);
        invariants(&short);
        let Status::Refused(x) = &short.status else {
            panic!("missing refusal for {d:?}, observed {:?}", short.status);
        };
        assert_eq!(x.dimension, d);
        assert_eq!(x.ceiling, required - 1);
        assert!(!x.storage);
        assert!(!short.clean);
    }

    for d in [Dimension::Entries, Dimension::Descriptors] {
        let required = match d {
            Dimension::Entries => baseline.evidence.entries.len(),
            Dimension::Descriptors => baseline.evidence.records.len(),
            _ => unreachable!(),
        };
        for capacity in [required, required - 1, 0] {
            let mut p = plan.clone();
            if d == Dimension::Entries {
                p.entries = capacity;
            } else {
                p.descriptors = capacity;
            }
            let r = inspect(&p);
            if capacity == required {
                same_semantics(&baseline, &r);
            } else {
                let Status::Refused(x) = &r.status else {
                    panic!("missing storage refusal {d:?}");
                };
                assert_eq!(x.dimension, d);
                assert_eq!(x.ceiling, capacity as u64);
                assert!(x.storage);
                assert!(x.used + x.additional > x.ceiling);
                assert!(!r.clean);
            }
        }
    }

    let mut p = plan.clone();
    p.limits = Meter::OPEN.with(Dimension::Windows, 0).with(Dimension::Work, 0);
    let r = inspect(&p);
    assert!(matches!(&r.status, Status::Refused(x)
        if x.dimension == Dimension::Windows && x.used == 0 && x.additional == 1));
    assert_eq!(r.usage.get(Dimension::Windows), 0);
    assert_eq!(r.usage.get(Dimension::Work), 0);

    let mut p = plan.clone();
    p.findings = 0;
    p.limits.set(Dimension::Findings, 0);
    let r = inspect(&p);
    assert!(matches!(&r.status, Status::Refused(x)
        if x.dimension == Dimension::Findings));
    assert_eq!(r.total, 0);
    assert_eq!(r.omitted, 0);

    let mut p = plan.clone();
    p.limits.set(Dimension::Chunks, 0);
    p.limits.set(Dimension::Descriptors, 0);
    let r = inspect(&p);
    assert!(matches!(&r.status, Status::Refused(x)
        if x.dimension == Dimension::Chunks));
    assert_eq!(r.usage.get(Dimension::Chunks), 0);
    assert_eq!(r.usage.get(Dimension::Descriptors), 0);

    prefixes(&plan);
}

#[test]
fn declared_extent_ceiling_uses_relative_coordinates() {
    let f = decorated();
    let n = f.end() - f.base;
    let mut p = Plan::guarded(&f);
    p.limits.set(Dimension::Extent, n);
    let r = inspect(&p);
    assert!(r.clean);
    p.limits.set(Dimension::Extent, n - 1);
    let r = inspect(&p);
    assert!(matches!(&r.status, Status::Refused(x)
        if x.dimension == Dimension::Extent && x.ceiling == n - 1));
}

#[test]
fn explicit_source_end_and_discontinuous_evidence() {
    let f = decorated();
    let a = f.audio();
    let mut p = Plan::dense(&f);
    p.end = None;
    p.windows = Some(std::iter::once(f.base..a.start).collect());
    with_inspector(&p, |i| {
        let before = drive(i, &p);
        assert_eq!(before.evidence.covered.end, a.start);
        let result = i.confirm(wav::Revision(REVISION), span(a.end..f.end()));
        match result {
            Ok(_) => {
                let after = snapshot(i);
                assert_eq!(after.evidence.covered.end, a.start);
                assert!(!after.clean);
            }
            Err(e) => {
                assert!(matches!(input_error(e), SubmissionError::WrongWindow(_) | SubmissionError::State));
                assert_eq!(snapshot(i).evidence.covered.end, a.start);
            }
        }
    });
}
