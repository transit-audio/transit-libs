//! Independent report expectations from the synthetic words in tests/oracle.
//! Regenerate the in-memory files with cargo test --test report.
#[allow(dead_code)]
mod oracle;
use transit_audio_file_aiff::*;

const GUARD: Sample = Sample::Signed(71);

fn limits() -> Limits {
    Limits {
        extent: 512,
        inspected: 512,
        skipped: 512,
        chunks: 8,
        metadata_bytes: 512,
        descriptors: 8,
        requests: 64,
        channels: 3,
        frames: 6,
        block_bytes: 512,
        scratch: 512,
        work: 1024,
    }
}

fn inspect(file: &[u8]) -> Inspector<'static> {
    let mut i = Inspector::new(Revision(1), SizeMode::Strict, limits(), None, None);
    while i.layout().is_none() {
        let offset = i.need().unwrap().offset;
        let step = i.feed(Window { revision: Revision(1), at: offset, bytes: &file[offset as usize..] }, true).unwrap();
        assert!(step.need.is_none_or(|need| need.offset > offset));
    }
    i
}

fn finite(examined: u64, peak: f64) -> ChannelReport {
    let mut expected = ChannelReport::default();
    expected.examined = examined;
    expected.max_finite = Some(peak);
    expected
}

#[test]
fn declared_signed_width_and_strict_frame_boundary() {
    for case in oracle::integers() {
        let i = inspect(&case.file);
        let mut scratch = [0; 12];
        let mut r = Reader::new(i.layout().unwrap(), Revision(1), Padding::Reject, limits(), &mut scratch).unwrap();
        let mut dst = [GUARD; 6];
        let mut reports = [ChannelReport::default(); 3];
        let result = r.read_with_report(
            Window { revision: Revision(1), at: case.audio.start as u64, bytes: &case.file[case.audio] },
            true,
            &mut dst,
            &mut reports,
        );
        // Channels are (minimum, maximum), (zero, -1), (maximum, minimum).
        let unit = 1.0 / f64::from(1_u32 << (case.bits - 1));
        let words = case.samples.map(Sample::Signed);
        if case.first_warning.is_some() {
            assert!(matches!(result, Err(ReadError::Noncanonical(Location { frame: 1, channel: 1 }))));
            assert_eq!(r.progress().produced_frames, 1);
            assert_eq!(dst[..3], words[..3]);
            assert_eq!(dst[3..], [GUARD; 3]);
            assert_eq!(reports, [finite(1, 1.0), finite(1, 0.0), finite(1, 1.0 - unit)]);
        } else {
            assert_eq!(result.unwrap().produced_frames, 2);
            assert_eq!(dst, words);
            assert_eq!(reports, [finite(2, 1.0), finite(2, unit), finite(2, 1.0)]);
        }
    }
}

#[test]
fn split_then_seek_preserves_float_words_and_counts_only_this_call() {
    for (tag, file) in oracle::floats() {
        let i = inspect(&file);
        let (words, stride, peak, first, count) = if tag[2] == b'3' {
            (oracle::F32.map(Sample::Float32).to_vec(), 8, [f64::from(f32::MAX); 2], [3, 2], [1, 2])
        } else {
            (oracle::F64.map(Sample::Float64).to_vec(), 16, [2.0, f64::MAX], [2, 2], [1, 1])
        };
        let frames = words.len() / 2;
        let exceptional = (frames - 2) as u64;
        for cut in stride..2 * stride {
            let mut scratch = [0; 16];
            let mut r = Reader::new(i.layout().unwrap(), Revision(1), Padding::Warn, limits(), &mut scratch).unwrap();
            let mut dst = [GUARD; 12];
            let mut reports = [finite(99, 9.0); 2];
            let p = r.read_with_report(Window { revision: Revision(1), at: 72, bytes: &file[72..72 + cut] }, false, &mut dst, &mut reports).unwrap();
            assert_eq!((p.consumed, p.produced_frames), (cut, 1));
            assert_eq!(reports, [finite(1, 0.0); 2]);
            assert_eq!(reports[1].max_finite.unwrap().to_bits(), 0);
            let at = 72 + cut;
            let p =
                r.read_with_report(Window { revision: Revision(1), at: at as u64, bytes: &file[at..] }, true, &mut dst[2..], &mut reports).unwrap();
            assert_eq!(p.produced_frames, frames - 1);
            assert_eq!(dst[..words.len()], words);
            assert_eq!(
                reports,
                [0, 1].map(|ch| {
                    let mut expected = finite((frames - 1) as u64, peak[ch]);
                    expected.source_nonfinite = 2;
                    expected.first_nonfinite_frame = Some(exceptional);
                    expected.finite_over_one = count[ch];
                    expected.first_over_one_frame = Some(first[ch]);
                    expected.narrowing_overflow = None;
                    expected
                })
            );
            assert_eq!(r.usage().work, (6 + frames * (stride + 2)) as u64);
            r.seek(Revision(1), exceptional as u32).unwrap();
            let at = 72 + (frames - 2) * stride;
            r.read_with_report(Window { revision: Revision(1), at: at as u64, bytes: &file[at..] }, true, &mut dst, &mut reports).unwrap();
            let mut expected = ChannelReport::default();
            expected.examined = 2;
            expected.source_nonfinite = 2;
            expected.first_nonfinite_frame = Some(exceptional);
            assert_eq!(reports, [expected; 2]);
        }
    }
}

#[test]
fn refusal_before_clear_retains_previous_progress_and_budget() {
    let file = &oracle::floats()[0].1;
    let i = inspect(file);
    let mut scratch = [0; 8];
    let mut r = Reader::new(i.layout().unwrap(), Revision(1), Padding::Warn, Limits { work: 11, ..limits() }, &mut scratch).unwrap();
    let mut dst = [GUARD; 12];
    r.read(Window { revision: Revision(1), at: 72, bytes: &file[72..81] }, false, &mut dst).unwrap();
    dst.fill(GUARD);
    let mut reports = [finite(7, 1.0); 3];
    for len in [1, 3, 2] {
        let result = r.read_with_report(Window { revision: Revision(1), at: 81, bytes: &file[81..] }, true, &mut dst, &mut reports[..len]);
        if len == 2 {
            assert!(matches!(result, Err(ReadError::Input(Error::Limit { resource: "work", used: 10, required: 12, .. }))));
        } else {
            assert!(matches!(result, Err(ReadError::Input(Error::Shape))));
        }
        let p = r.progress();
        assert_eq!((p.consumed, p.produced_frames, p.next_frame), (9, 1, 1));
        assert_eq!(p.need.unwrap().offset, 81);
        let u = r.usage();
        assert_eq!((u.work, u.inspected, u.requests), (10, 9, 1));
        assert_eq!(reports, [finite(7, 1.0); 3]);
        assert_eq!(dst, [GUARD; 12]);
    }
}

#[test]
fn one_work_unit_short_never_commits_half_a_stereo_frame() {
    let file = &oracle::floats()[0].1;
    let i = inspect(file);
    for staged in [0, 7] {
        // One plain staging request if needed, one report request, two clears,
        // three eight-byte frames and only five of six sample charges.
        let work = u64::from(staged != 0) + 1 + 2 + 24 + 5;
        let mut scratch = [0; 8];
        let mut r = Reader::new(i.layout().unwrap(), Revision(1), Padding::Warn, Limits { work, ..limits() }, &mut scratch).unwrap();
        let mut dst = [GUARD; 12];
        let mut reports = [finite(99, 5.0); 2];
        let at = 72 + staged;
        if staged != 0 {
            r.read(Window { revision: Revision(1), at: 72, bytes: &file[72..at] }, false, &mut dst).unwrap();
        }
        let result = r.read_with_report(Window { revision: Revision(1), at: at as u64, bytes: &file[at..] }, true, &mut dst, &mut reports);
        assert!(matches!(result, Err(ReadError::Input(Error::Limit { resource: "work", .. }))));
        assert_eq!(r.progress().produced_frames, 2);
        assert_eq!(dst[..4], oracle::F32.map(Sample::Float32)[..4]);
        assert_eq!(dst[4..], [GUARD; 8]);
        assert_eq!(reports, [finite(2, f64::from(f32::from_bits(1))), finite(2, f64::from(f32::from_bits(0x007f_ffff)))]);
    }
}

#[test]
fn reported_prefix_stops_at_declared_end_with_spare_output() {
    for (bits, tag, data, sample) in
        [(24, None, &[0x40, 0, 0][..], Sample::Signed(1 << 22)), (32, Some(*b"fl32"), &[0x3f, 0, 0, 0][..], Sample::Float32(0x3f00_0000))]
    {
        let file = oracle::file(1, 1, bits, tag, data);
        let i = inspect(&file);
        let mut scratch = [0; 4];
        let mut r = Reader::new(i.layout().unwrap(), Revision(1), Padding::Reject, limits(), &mut scratch).unwrap();
        let offset = r.progress().need.unwrap().offset;
        let mut window = file[offset as usize..].to_vec();
        window.extend_from_slice(&[0xff; 8]);
        let mut dst = [GUARD; 3];
        let mut reports = [ChannelReport::default()];
        let step = r.read_with_report(Window { revision: Revision(1), at: offset, bytes: &window }, true, &mut dst, &mut reports).unwrap();
        assert_eq!((step.consumed, step.produced_frames), (data.len(), 1));
        assert!(step.need.is_none());
        assert_eq!(dst, [sample, GUARD, GUARD]);
        assert_eq!(reports, [finite(1, 0.5)]);
    }
}
