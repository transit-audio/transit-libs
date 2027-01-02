//! Native frame boundaries, diagnostics and metadata edge cases.
use super::*;

#[test]
fn short_frame_requires_explicit_native_extent() {
    let prefix = info(16, 32, 1, 16, 48000, 0);
    let first = chunk(false, 0, 24);
    let mut tag = [0; 128];
    tag[..3].copy_from_slice(b"TAG");
    for (n, rule) in [(5, "F.BlockMin"), (19, "F.FixedSize")] {
        let last = chunk(false, 1, n);
        let native = first.len() + last.len();
        for extra in [&tag[..], b"junk"] {
            let mut span = last.clone();
            span.extend(extra);
            let mut d = decoder(&prefix, native + extra.len(), LIMIT);
            advance(&mut d, &first, 24);
            let err = refuse(&mut d, &span, rule);
            let end = 42 + native as u64;
            assert_eq!(err.short_frame_end(), Some(end));
            assert_eq!(err.observed, Some(end));
            assert_eq!(err.declared, None);
            assert_eq!((err.byte, err.bit), (42 + first.len() as u64 + 5, 0));
            assert_eq!(d.observed_frame_bytes(), Some((first.len() as u64, first.len() as u64)));
            let mut retry = Decoder::new(prefix42(&prefix).unwrap(), 42, err.short_frame_end().unwrap(), LIMIT);
            advance(&mut retry, &first, 24);
            advance(&mut retry, &last, n.into());
            retry.finish().unwrap();
            assert_eq!(retry.offset(), end);
        }
    }
}

#[test]
fn frame_header_faults_are_absolute() {
    let p = mono(16);
    let a = chunk(false, 0, 16);
    let start = 42 + a.len() as u64;
    let mut d = decoder(&p, a.len() * 2, LIMIT);
    advance(&mut d, &a, 16);
    assert!(d.finish().is_err());
    let e = refuse(&mut d, &chunk(true, 1, 16), "F.Strategy");
    assert_eq!((e.byte, e.bit), (start + 1, 7));
    let e = refuse(&mut d, &chunk(false, 3, 16), "F.Number");
    assert_eq!(e.byte, start + 4);
    advance(&mut d, &chunk(false, 1, 16), 16);
    d.finish().unwrap();
    let e = reject(&p, &chunk(false, 1, 16), "F.Number");
    assert_eq!(e.byte, 46);
    let mut damaged = a.clone();
    damaged[1] ^= 2;
    let e = reject(&p, &damaged, "F.Sync");
    assert_eq!((e.byte, e.bit), (43, 6));
    reject(&info(16, 16, 2, 16, 48000, 0), &a, "U.Channels");
}

#[test]
fn explicit_lengths_fail_before_publication() {
    let a = chunk(false, 0, 16);
    let b = chunk(false, 1, 16);
    let mut d = decoder(&info(16, 16, 1, 16, 48000, 31), a.len() + b.len(), LIMIT);
    advance(&mut d, &a, 16);
    refuse(&mut d, &b, "F.Total");
    let mut d = decoder(&info(16, 16, 1, 16, 48000, 33), a.len() + b.len(), LIMIT);
    advance(&mut d, &a, 16);
    advance(&mut d, &b, 16);
    let e = bad(d.finish(), "F.Total");
    assert_eq!((e.byte, e.bit), (21, 4));
    let mut beyond = Decoder::new(prefix42(&mono(16)).unwrap(), 137, 93, LIMIT);
    let e = refuse(&mut beyond, &a, "X.Truncated");
    assert_eq!((e.byte, e.bit), (93, 0));
    let e = bad(beyond.finish(), "X.Truncated");
    assert_eq!((e.byte, e.bit), (93, 0));
    for (min, max) in [(13, 0), (0, 11)] {
        assert_eq!(reject(&bounded(min, max), &a, "F.FrameBytes").byte, 42);
    }
}

#[test]
fn number_rejections_precede_continuation_requests() {
    let p = mono(16);
    for lead in [192, 193] {
        let mut d = decoder(&p, 64, LIMIT);
        refuse(&mut d, &[255, 249, 96, 0, lead], "F.NumberCode");
    }
    let mut bits = Bits::default();
    bits.constant(16, 1);
    for tail in [[128; 5], [191; 5]] {
        let mut h = vec![255, 249, 96, 0, 254, 129];
        h.extend(tail);
        h.push(15);
        reject(&p, &seal(h, &bits), "F.NumberCode");
    }
}

#[test]
fn strict_metadata_lengths_and_positions() {
    let mut p = mono(16);
    p[7] = 35;
    p.push(0);
    bad(prefix42(&p), "M.InfoLength");
    p[4] = 255;
    p[7] = 34;
    bad(prefix42(&p), "M.Type127");
    assert!(prefix42(&mono(3)).is_err());
    for (kind, mut body) in [(4, tags(&[b"K=V"])), (6, picture(3))] {
        validate_metadata(&metadata(&[(kind, &body)]), LIMIT).unwrap();
        body.push(0);
        assert!(validate_metadata(&metadata(&[(kind, &body)]), LIMIT).is_err());
    }
    bad(validate_metadata(&metadata(&[(1, &[0, 0, 1])]), LIMIT), "M.Padding");
    let a = metadata(&[(2, b"abc")]);
    assert_eq!(bad(validate_metadata(&a, LIMIT), "M.Application").byte, 43);
    let a = metadata(&[(4, &tags(&[b"A=ok\xff"]))]);
    assert_eq!(bad(validate_metadata(&a, LIMIT), "M.Tags").byte, a.len() as u64 - 1);
}

#[test]
fn leading_tag_version_and_synchsafe_size() {
    let mut p = [0; 42];
    p[..10].copy_from_slice(b"ID3\x02\0\0\0\0\0\x06");
    assert_eq!(bad(prefix42(&p), "N.LeadingTag").declared, Some(16));
    for pos in 6..10 {
        let mut broken = p;
        broken[pos] |= 128;
        assert_ne!(prefix42(&broken).unwrap_err().rule, "N.LeadingTag");
    }
    p[9] = 33;
    bad(Inspection::new(42, LIMIT).step(&p), "X.Truncated");
}

#[test]
fn one_metadata_header_and_one_fixed_frame() {
    let p = info(16, 32, 1, 16, 48000, 0);
    let a = chunk(false, 0, 7);
    let mut inspect = Inspection::new(42 + a.len() as u64, LIMIT);
    assert!(matches!(inspect.step(&[]).unwrap(), Inspect::Read { offset: 0, len: 42 }));
    assert!(matches!(inspect.step(&p).unwrap(), Inspect::Done { audio: 42, .. }));
    assert_eq!(inspect.inspected_bytes(), 42);
    assert_eq!(inspect.metadata_bytes(), 38);
    let mut d = decoder(&p, a.len(), LIMIT);
    advance(&mut d, &a, 7);
    d.finish().unwrap();
    assert_eq!(d.blocking(), transit_audio_file_flac::Blocking::Fixed);
    let mut incomplete = p;
    incomplete[4] = 0;
    let e = bad(Inspection::new(45, LIMIT).step(&incomplete), "X.Truncated");
    assert_eq!(e.byte, 45);
}
