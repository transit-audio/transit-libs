use super::q_adapter::*;
use super::q_binding::*;
use super::q_fixtures::*;
use super::q_model::*;
use transit_audio_file_wav as wav;

fn model_selection(f: &Image, stride: u16) -> Selection {
    let a = f.audio();
    Selection::new(a.start, stride, a.end, a.end, a.start, a.end).unwrap()
}

fn expected_state(actual: CursorState, expected: Cursor) {
    assert_eq!(actual.frame, expected.next);
    assert_eq!(actual.pending, expected.pending);
    assert_eq!(actual.required, expected.required().unwrap());
}

fn same_position(a: CursorState, b: CursorState) {
    assert_eq!(a.frame, b.frame);
    assert_eq!(a.pending, b.pending);
    assert_eq!(a.required, b.required);
}

fn check_selection(s: &wav::Selection, f: &Image, expected: Selection, low: u64, high: u64) {
    assert_eq!(s.revision().0, REVISION);
    assert_eq!(s.occurrence(), 0);
    assert_eq!(s.origin(), f.audio().start);
    assert_eq!(range(&s.range()), low..high);
    assert_eq!(s.first(), expected.first);
    assert_eq!(s.end(), expected.end);
    assert_eq!(s.layout().stride, expected.stride);
}

fn checked_delivery(actual: &mut wav::Cursor<'_>, expected: &mut Cursor, image: &Image, window: &[u8], count: u64, capacity: u64) -> Vec<u8> {
    let at = expected.required().unwrap();
    let result = expected.take(at, count, capacity, window.len() as u64).unwrap();
    let prior = state(actual);
    let mut destination = Vec::new();
    {
        let d = read(actual, REVISION, at, window, expected.next, count, capacity, None).expect("admitted frame request");
        assert_eq!(d.consumed, result.consumed);
        assert_eq!(d.delivered, result.delivered);
        assert_eq!(d.next.frame, result.after.next);
        assert_eq!(d.next.pending, result.after.pending);
        assert_eq!(d.next.required, result.required);
        if let Some(r) = &result.staged {
            assert_eq!(d.staged, image.wire(r.clone()));
            assert_eq!(d.staged.len(), usize::from(expected.selection.stride));
            destination.extend_from_slice(d.staged);
        } else {
            assert!(d.staged.is_empty());
        }
        if let Some(r) = &result.direct {
            let start = usize::try_from(r.start - at).unwrap();
            let end = usize::try_from(r.end - at).unwrap();
            assert_eq!(d.direct, image.wire(r.clone()));
            assert_eq!(d.direct.as_ptr(), window[start..end].as_ptr());
            assert_eq!(d.direct.len(), end - start);
            destination.extend_from_slice(d.direct);
        } else {
            assert!(d.direct.is_empty());
        }
        assert_eq!(destination.len() as u64, result.delivered * u64::from(expected.selection.stride));
        match &d.state {
            wav::DeliveryState::Complete => {
                assert_eq!(d.delivered, count);
            }
            wav::DeliveryState::Capacity => {
                assert!(capacity < count);
                assert_eq!(d.delivered, capacity);
                assert_eq!(d.next.pending, 0);
            }
            wav::DeliveryState::Need(need) => {
                assert_eq!(need.start, result.required);
                assert!(need.end > need.start);
                assert!(d.delivered < count);
                assert!(d.delivered < capacity);
            }
            wav::DeliveryState::Scratch { available, required } => {
                panic!("unexpected scratch shortage {available} of {required}");
            }
        }
        if d.consumed == 0 && d.delivered == 0 {
            assert!(matches!(&d.state, wav::DeliveryState::Complete | wav::DeliveryState::Need(_)));
        }
    }
    let after = state(actual);
    expected_state(after, result.after);
    assert_eq!(after.usage.get(Dimension::Examined) - prior.usage.get(Dimension::Examined), result.consumed);
    assert_eq!(after.usage.get(Dimension::Windows) - prior.usage.get(Dimension::Windows), 1);
    assert_eq!(after.usage.get(Dimension::Work) - prior.usage.get(Dimension::Work), result.consumed + 1);
    *expected = result.after;
    destination
}

fn failure<T>(result: Result<T, AccessFailure>) -> AccessFailure {
    match result {
        Ok(_) => panic!("operation unexpectedly succeeded"),
        Err(e) => e,
    }
}

fn seek(c: &mut wav::Cursor<'_>, revision: u64, frame: u64) -> Result<CursorState, AccessFailure> {
    let p = c.seek(wav::Revision(revision), frame).map_err(access_error)?;
    let after = state(c);
    assert_eq!(p.frame, after.frame);
    assert_eq!(p.required, after.required);
    assert_eq!(p.pending, after.pending);
    Ok(after)
}

fn batch(c: &mut wav::Cursor<'_>, revision: u64, budget: Meter) -> Result<CursorState, AccessFailure> {
    c.begin_batch(wav::Revision(revision), limits(budget)).map_err(access_error)?;
    Ok(state(c))
}

fn audio_with_tail() -> Image {
    let mut f = pcm(11, 3, 24, 11);
    f.push(*b"tail", &[0x34, 0x00, 0x35], 0x99);
    f.finish();
    f
}

#[test]
fn selection_requires_real_eligible_report() {
    let f = audio_with_tail();
    let a = f.audio();
    let p = Plan::guarded(&f);
    with_inspector(&p, |i| {
        let early = select(i, REVISION, 0, a.clone());
        assert_eq!(failure(early), AccessFailure::Unclean);
        let report = drive(i, &p);
        assert!(report.clean);
        for (low, high, why) in [
            (a.start + 1, a.end, AccessFailure::Misaligned),
            (a.start, a.end - 1, AccessFailure::Misaligned),
            (a.start + 18, a.start + 9, AccessFailure::Reversed),
            (a.start - 9, a.end, AccessFailure::Unproved),
            (a.start, a.end + 9, AccessFailure::Unproved),
        ] {
            assert_eq!(failure(select(i, REVISION, 0, low..high)), why);
        }
        assert_eq!(failure(select(i, REVISION + 1, 0, a.clone())), AccessFailure::Stale);
        assert_eq!(failure(select(i, REVISION, 1, a.clone())), AccessFailure::Occurrence);
        let s = select(i, REVISION, 0, a.clone()).unwrap();
        check_selection(&s, &f, model_selection(&f, 9), a.start, a.end);
        let bad = s.cursor(wav::Revision(REVISION + 1), &mut [], wav::Limits::UNLIMITED).map_err(access_error);
        assert_eq!(failure(bad), AccessFailure::Stale);
    });

    let broken = simple(3, basic(1, 2, 1, 16), &samples(7), None);
    let mut p = Plan::dense(&broken);
    p.findings = 0;
    with_inspector(&p, |i| {
        let r = drive(i, &p);
        assert!(r.omitted > 0);
        assert!(!r.clean);
        let a = broken.audio();
        assert_eq!(failure(select(i, REVISION, 0, a.start..a.start + 4)), AccessFailure::Unclean);
    });

    let mut partial = Plan::dense(&f);
    partial.end = None;
    partial.windows = Some(std::iter::once(f.base..a.start).collect());
    with_inspector(&partial, |i| {
        let r = drive(i, &partial);
        assert!(!r.clean);
        assert_eq!(failure(select(i, REVISION, 0, a.clone())), AccessFailure::Unclean);
    });
}

#[test]
fn empty_and_original_coordinate_subranges() {
    let f = audio_with_tail();
    let a = f.audio();
    let plan = Plan::guarded(&f);
    with_inspector(&plan, |i| {
        assert!(drive(i, &plan).clean);
        let empty = select(i, REVISION, 0, a.end..a.end).unwrap();
        let mut scratch = [0u8; 9];
        let mut cursor = open_cursor(&empty, &mut scratch, Meter::OPEN).unwrap();
        assert_eq!(empty.first(), 11);
        assert_eq!(empty.end(), 11);
        for _ in 0..3 {
            let d = read(&mut cursor, REVISION, a.end, f.wire(a.end..f.end()), 11, 0, 27, None).unwrap();
            assert_eq!((d.consumed, d.delivered), (0, 0));
            assert!(matches!(&d.state, wav::DeliveryState::Complete));
            assert!(d.direct.is_empty());
            assert!(d.staged.is_empty());
        }
        let sub = select(i, REVISION, 0, a.start + 18..a.start + 63).unwrap();
        let s = Selection::new(a.start, 9, a.end, a.end, a.start + 18, a.start + 63).unwrap();
        check_selection(&sub, &f, s, a.start + 18, a.start + 63);
        let mut scratch = [0u8; 9];
        let mut c = open_cursor(&sub, &mut scratch, Meter::OPEN).unwrap();
        let mut expected = Cursor::begin(s);
        expected_state(state(&c), expected);
        assert_eq!(failure(seek(&mut c, REVISION, 1)), AccessFailure::BeforeStart);
        let b = checked_delivery(&mut c, &mut expected, &f, f.wire(a.start + 18..f.end()), 5, 90);
        assert_eq!(b, f.wire(a.start + 18..a.start + 63));
        assert_eq!(failure(read(&mut c, REVISION, a.start + 63, &[], 7, 1, 1, None,)), AccessFailure::PastEnd);
    });
}

#[test]
fn every_interior_split_and_excess_input() {
    let f = audio_with_tail();
    let a = f.audio();
    let selected = selected(&f);
    let s = model_selection(&f, 9);
    for split in 1..9 {
        let mut scratch = [0u8; 9];
        let mut actual = open_cursor(&selected, &mut scratch, Meter::OPEN).unwrap();
        let mut expected = Cursor::begin(s);
        let first = f.wire(a.start..a.start + split);
        let b = checked_delivery(&mut actual, &mut expected, &f, first, 11, 11);
        assert!(b.is_empty());
        let before = state(&actual);
        assert_eq!(failure(seek(&mut actual, REVISION, 12)), AccessFailure::PastEnd);
        assert_eq!(state(&actual), before);
        assert_eq!(failure(batch(&mut actual, REVISION, Meter::OPEN)), AccessFailure::Fragment);
        assert_eq!(state(&actual), before);

        let mut host = vec![0x62; 3];
        host.extend_from_slice(f.wire(a.start + split..f.end()));
        let b = checked_delivery(&mut actual, &mut expected, &f, &host[3..], 11, 3);
        assert_eq!(b, f.wire(a.start..a.start + 27));
        assert_eq!(expected.pending, 0);
        let b = checked_delivery(&mut actual, &mut expected, &f, f.wire(a.start + 27..f.end()), 8, 100);
        assert_eq!(b, f.wire(a.start + 27..a.end));
        assert_eq!(expected.next, 11);
        for _ in 0..2 {
            let b = checked_delivery(&mut actual, &mut expected, &f, f.wire(a.end..f.end()), 0, 7);
            assert!(b.is_empty());
        }
    }
}

#[test]
fn individual_bytes_and_reused_windows() {
    let f = audio_with_tail();
    let a = f.audio();
    let selected = selected(&f);
    let mut scratch = [0u8; 9];
    let mut actual = open_cursor(&selected, &mut scratch, Meter::OPEN).unwrap();
    let mut expected = Cursor::begin(model_selection(&f, 9));
    let mut assembled = Vec::new();
    let mut reused = [0xa5u8; 3];
    for at in a.clone() {
        let count = expected.selection.end - expected.next;
        reused[1] = f.wire(at..at + 1)[0];
        let b = checked_delivery(&mut actual, &mut expected, &f, &reused[1..2], count, 11);
        assembled.extend_from_slice(&b);
        reused.fill(0x75);
    }
    assert_eq!(assembled, f.wire(a.clone()));
    assert_eq!(state(&actual).usage.get(Dimension::Examined), 99);
    assert_eq!(state(&actual).usage.get(Dimension::Windows), 99);
    assert_eq!(state(&actual).usage.get(Dimension::Work), 198);
}

#[test]
fn arbitrary_partial_schedules() {
    for (channels, bits) in [(1, 8), (2, 16), (3, 24), (5, 32)] {
        let f = pcm(5, channels, bits, 53);
        let a = f.audio();
        let stride = channels * bits.div_ceil(8);
        let selection = selected(&f);
        for step in [1u64, 2, 3, 5, 7, 13, 17, 31, 67] {
            let mut scratch = [0u8; 20];
            let mut actual = open_cursor(&selection, &mut scratch[..stride as usize], Meter::OPEN).unwrap();
            let mut expected = Cursor::begin(model_selection(&f, stride));
            let mut contents = Vec::new();
            let mut operations = 0;
            while expected.next < expected.selection.end {
                operations += 1;
                assert!(operations <= 2000);
                let start = expected.required().unwrap();
                let end = start.saturating_add(step).min(a.end);
                let count = expected.selection.end - expected.next;
                let capacity = 1 + operations % 7;
                let bytes = checked_delivery(&mut actual, &mut expected, &f, f.wire(start..end), count, capacity);
                contents.extend_from_slice(&bytes);
            }
            assert_eq!(contents, f.wire(a.clone()));
            assert_eq!(expected.pending, 0);
            assert_eq!(state(&actual).usage.get(Dimension::Examined), a.end - a.start);
        }
    }
}

#[test]
fn seek_travel_and_explicit_batch() {
    let f = audio_with_tail();
    let a = f.audio();
    let selection = selected(&f);
    let mut scratch = [0u8; 9];
    let mut actual = open_cursor(&selection, &mut scratch, Meter::OPEN).unwrap();
    let mut expected = Cursor::begin(model_selection(&f, 9));
    checked_delivery(&mut actual, &mut expected, &f, f.wire(a.start..a.start + 4), 3, 3);
    let prior = state(&actual);
    let (next, travel) = expected.seek(5).unwrap();
    let after = seek(&mut actual, REVISION, 5).unwrap();
    assert_eq!(after.usage.get(Dimension::Travel) - prior.usage.get(Dimension::Travel), travel);
    assert_eq!(travel, 41);
    expected_state(after, next);
    let again = seek(&mut actual, REVISION, 5).unwrap();
    assert_eq!(again.usage.get(Dimension::Seeks), after.usage.get(Dimension::Seeks) + 1);
    assert_eq!(again.usage.get(Dimension::Travel), after.usage.get(Dimension::Travel));
    let fresh = batch(&mut actual, REVISION, Meter::OPEN).unwrap();
    for d in [Dimension::Windows, Dimension::Seeks, Dimension::Travel, Dimension::Examined, Dimension::Work] {
        assert_eq!(fresh.usage.get(d), 0);
    }
    expected_state(fresh, next);
    let mut expected = next;
    let bytes = checked_delivery(&mut actual, &mut expected, &f, f.wire(a.start + 45..a.end), 2, 2);
    assert_eq!(bytes, f.wire(a.start + 45..a.start + 63));

    let previous = state(&actual);
    let backward = seek(&mut actual, REVISION, 0).unwrap();
    assert_eq!(backward.usage.get(Dimension::Travel) - previous.usage.get(Dimension::Travel), 63);
    assert_eq!(backward.required, a.start);
}

#[test]
fn stale_revision_with_pending_fragment() {
    let f = audio_with_tail();
    let a = f.audio();
    let selection = selected(&f);
    let mut scratch = [0u8; 9];
    let mut actual = open_cursor(&selection, &mut scratch, Meter::OPEN).unwrap();
    let mut expected = Cursor::begin(model_selection(&f, 9));
    checked_delivery(&mut actual, &mut expected, &f, f.wire(a.start..a.start + 4), 2, 2);
    let before = state(&actual);
    let wrong = REVISION ^ 1;
    assert_eq!(failure(read(&mut actual, wrong, a.start + 4, f.wire(a.start + 4..a.end), 0, 2, 2, None,)), AccessFailure::Stale);
    assert_eq!(state(&actual), before);
    assert_eq!(failure(seek(&mut actual, wrong, 1)), AccessFailure::Stale);
    assert_eq!(state(&actual), before);
    assert_eq!(failure(batch(&mut actual, wrong, Meter::OPEN)), AccessFailure::Stale);
    assert_eq!(state(&actual), before);
    let b = checked_delivery(&mut actual, &mut expected, &f, f.wire(a.start + 4..a.end), 2, 2);
    assert_eq!(b, f.wire(a.start..a.start + 18));
}

#[test]
fn errors_and_confirmed_short_storage() {
    let f = audio_with_tail();
    let a = f.audio();
    let selection = selected(&f);
    for (revision, absolute, start, count, capacity, why) in [
        (REVISION + 1, a.start, 0, 1, 1, AccessFailure::Stale),
        (REVISION, a.start + 1, 0, 1, 1, AccessFailure::WrongWindow { required: a.start }),
        (REVISION, a.start, 1, 1, 1, AccessFailure::WrongFrame { expected: 0 }),
        (REVISION, a.start, 0, 12, 12, AccessFailure::PastEnd),
    ] {
        let mut scratch = [0u8; 9];
        let mut c = open_cursor(&selection, &mut scratch, Meter::OPEN).unwrap();
        let prior = state(&c);
        let result = read(&mut c, revision, absolute, f.wire(a.clone()), start, count, capacity, None);
        assert_eq!(failure(result), why);
        same_position(state(&c), prior);
    }

    let mut scratch = [0u8; 9];
    let mut c = open_cursor(&selection, &mut scratch, Meter::OPEN).unwrap();
    let before = state(&c);
    let result = read(&mut c, REVISION, a.start, f.wire(a.clone()), 0, 1, 0, None);
    match result {
        Err(AccessFailure::Capacity { available, required }) => {
            assert_eq!(available, 0);
            assert!(required > 0);
        }
        Ok(d) => {
            assert!(matches!(&d.state, wav::DeliveryState::Capacity));
            assert_eq!((d.consumed, d.delivered), (0, 0));
            assert!(d.direct.is_empty() && d.staged.is_empty());
        }
        Err(e) => panic!("unexpected zero-capacity error {e:?}"),
    }
    same_position(state(&c), before);

    let mut scratch = [0u8; 9];
    let mut c = open_cursor(&selection, &mut scratch, Meter::OPEN).unwrap();
    let r = read(&mut c, REVISION, a.start, f.wire(a.start..a.start + 3), 0, 1, 1, Some(a.start + 3));
    let AccessFailure::ShortStorage { end, required } = failure(r) else {
        panic!("short confirmed source was not distinguished");
    };
    assert_eq!(end, a.start + 3);
    assert!(required > end);

    let mut scratch = [0u8; 9];
    let mut c = open_cursor(&selection, &mut scratch, Meter::OPEN).unwrap();
    let d = read(&mut c, REVISION, a.start, f.wire(a.start..a.start + 3), 0, 1, 1, None).unwrap();
    assert!(matches!(&d.state, wav::DeliveryState::Need(_)));
    assert_eq!((d.consumed, d.delivered), (3, 0));

    let mut scratch = [0u8; 9];
    let mut c = open_cursor(&selection, &mut scratch, Meter::OPEN).unwrap();
    seek(&mut c, REVISION, 1).unwrap();
    let r = read(&mut c, REVISION, a.start + 9, &[], 1, MAX, 1, None);
    assert!(matches!(failure(r), AccessFailure::Arithmetic(ArithmeticKind::Address) | AccessFailure::Arithmetic(ArithmeticKind::Counter)));
}

#[test]
fn direct_delivery_without_fragment() {
    let f = pcm(5, 3, 24, 7);
    let a = f.audio();
    let s = selected(&f);
    let mut scratch = [0u8; 9];
    let mut c = open_cursor(&s, &mut scratch, Meter::OPEN).unwrap();
    let mut host = vec![0x13; 1];
    host.extend_from_slice(f.wire(a.clone()));
    host.extend_from_slice(&[0xc1, 0x22, 0x33]);
    let window = &host[1..];
    let d = read(&mut c, REVISION, a.start, window, 0, 7, 100, None).unwrap();
    assert_eq!(d.consumed, 63);
    assert_eq!(d.delivered, 7);
    assert!(d.staged.is_empty());
    assert_eq!(d.direct.as_ptr(), window.as_ptr());
    assert_eq!(d.direct, f.wire(a.clone()));
    assert!(matches!(&d.state, wav::DeliveryState::Complete));
}

#[test]
fn exact_and_short_physical_scratch() {
    let f = pcm(3, 2, 16, 8);
    let a = f.audio();
    let s = selected(&f);
    for capacity in [4usize, 3, 0] {
        let mut storage = [0x83u8; 4];
        let opened = open_cursor(&s, &mut storage[..capacity], Meter::OPEN);
        let mut c = match opened {
            Ok(c) => c,
            Err(AccessFailure::Refused(x)) if capacity < 4 => {
                assert_eq!(x.dimension, Dimension::Scratch);
                assert!(x.storage);
                assert_eq!(x.ceiling, capacity as u64);
                assert!(x.used + x.additional > x.ceiling);
                continue;
            }
            Err(AccessFailure::Capacity { available, required }) if capacity < 4 => {
                assert_eq!(available, capacity as u64);
                assert_eq!(required, 4);
                continue;
            }
            Err(e) => panic!("unexpected cursor construction error {e:?}"),
        };
        let before = state(&c);
        let result = read(&mut c, REVISION, a.start, f.wire(a.start..a.start + 3), 0, 1, 1, None);
        if capacity == 4 {
            let d = result.unwrap();
            assert_eq!((d.consumed, d.delivered), (3, 0));
            assert_eq!(d.next.pending, 3);
            assert!(matches!(&d.state, wav::DeliveryState::Need(_)));
            let b = read(&mut c, REVISION, a.start + 3, f.wire(a.start + 3..a.end), 0, 1, 1, None).unwrap();
            assert_eq!((b.consumed, b.delivered), (1, 1));
            assert_eq!(b.staged, f.wire(a.start..a.start + 4));
            continue;
        }
        match result {
            Err(AccessFailure::Refused(x)) => {
                assert_eq!(x.dimension, Dimension::Scratch);
                assert!(x.storage);
                assert_eq!(x.ceiling, capacity as u64);
                assert!(x.used + x.additional > x.ceiling);
                same_position(state(&c), before);
            }
            Err(AccessFailure::Capacity { available, required }) => {
                assert_eq!(available, capacity as u64);
                assert_eq!(required, 4);
                same_position(state(&c), before);
            }
            Ok(d) => match &d.state {
                wav::DeliveryState::Scratch { available, required } => {
                    assert_eq!(*available, capacity as u64);
                    assert_eq!(*required, 4);
                    assert_eq!(d.delivered, 0);
                    assert!(d.staged.is_empty() && d.direct.is_empty());
                }
                wav::DeliveryState::Need(_) if capacity == 3 => {
                    assert_eq!(d.consumed, 3);
                    assert_eq!(d.next.pending, 3);
                    let next = read(&mut c, REVISION, a.start + 3, f.wire(a.start + 3..a.end), 0, 1, 1, None);
                    match next {
                        Err(AccessFailure::Refused(x)) => {
                            assert_eq!(x.dimension, Dimension::Scratch);
                            assert!(x.storage);
                        }
                        Err(AccessFailure::Capacity { available, required }) => {
                            assert_eq!((available, required), (3, 4));
                        }
                        Ok(d) => {
                            assert!(matches!(&d.state, wav::DeliveryState::Scratch { available: 3, required: 4 }));
                            assert_eq!(d.delivered, 0);
                        }
                        Err(e) => panic!("unexpected final fragment error {e:?}"),
                    }
                }
                _ => panic!("missing explicit scratch shortage"),
            },
            Err(e) => panic!("unexpected fragment error {e:?}"),
        }
    }
}

#[test]
fn scratch_budget_is_separate_from_storage() {
    let f = pcm(3, 2, 16, 8);
    let a = f.audio();
    let s = selected(&f);
    for ceiling in [4u64, 3] {
        let mut scratch = [0u8; 4];
        let budget = Meter::OPEN.with(Dimension::Scratch, ceiling);
        let mut c = match open_cursor(&s, &mut scratch, budget) {
            Ok(c) => c,
            Err(AccessFailure::Refused(x)) if ceiling == 3 => {
                assert_eq!(x.dimension, Dimension::Scratch);
                assert_eq!(x.ceiling, 3);
                assert!(!x.storage);
                continue;
            }
            Err(e) => panic!("unexpected scratch budget result {e:?}"),
        };
        let result = read(&mut c, REVISION, a.start, f.wire(a.start..a.start + 3), 0, 1, 1, None);
        if ceiling == 4 {
            let d = result.unwrap();
            assert_eq!(d.next.pending, 3);
            assert_eq!(d.delivered, 0);
        } else {
            match result {
                Err(AccessFailure::Refused(x)) => {
                    assert_eq!(x.dimension, Dimension::Scratch);
                    assert_eq!(x.ceiling, ceiling);
                    assert!(!x.storage);
                }
                Ok(d) => {
                    assert!(matches!(&d.state, wav::DeliveryState::Scratch { available: 3, required: 4 }));
                }
                Err(e) => panic!("unexpected scratch ceiling error {e:?}"),
            }
        }
    }
}

#[test]
fn access_limit_boundaries() {
    let f = pcm(3, 2, 16, 8);
    let a = f.audio();
    let s = selected(&f);
    for (d, n) in
        [(Dimension::Windows, 1), (Dimension::RequestedFrames, 2), (Dimension::OfferedBytes, 8), (Dimension::Examined, 8), (Dimension::Work, 9)]
    {
        for limit in [n, n - 1] {
            let mut scratch = [0u8; 4];
            let budget = Meter::OPEN.with(d, limit);
            let mut c = open_cursor(&s, &mut scratch, budget).unwrap();
            let result = read(&mut c, REVISION, a.start, f.wire(a.start..a.start + 8), 0, 2, 2, None);
            if limit == n {
                let o = result.unwrap();
                assert_eq!((o.delivered, o.consumed), (2, 8));
            } else {
                let AccessFailure::Refused(x) = failure(result) else {
                    panic!("missing short limit refusal {d:?}");
                };
                assert_eq!(x.dimension, d);
                assert_eq!(x.ceiling, limit);
                assert!(x.used + x.additional > limit);
                assert!(!x.storage);
                let after = state(&c);
                if !matches!(d, Dimension::RequestedFrames | Dimension::OfferedBytes) {
                    assert_eq!(after.usage.get(d), x.used);
                }
                assert!(after.required <= a.start + 8);
                assert_eq!(after.required - a.start, after.usage.get(Dimension::Examined));
            }
        }
    }

    for (d, exact) in [(Dimension::Seeks, 1), (Dimension::Travel, 12), (Dimension::Work, 1)] {
        for limit in [exact, exact - 1] {
            let mut scratch = [0u8; 4];
            let mut c = open_cursor(&s, &mut scratch, Meter::OPEN.with(d, limit)).unwrap();
            let before = state(&c);
            let result = seek(&mut c, REVISION, 3);
            if limit == exact {
                assert_eq!(result.unwrap().frame, 3);
            } else {
                assert!(matches!(
                    result,
                    Err(AccessFailure::Refused(x))
                        if x.dimension == d && x.ceiling == limit
                ));
                assert_eq!(state(&c), before);
            }
        }
    }
}

#[test]
fn simultaneous_limits_and_validation_precedence() {
    let f = pcm(3, 2, 16, 8);
    let a = f.audio();
    let s = selected(&f);
    let simultaneous =
        Meter::OPEN.with(Dimension::Windows, 0).with(Dimension::RequestedFrames, 0).with(Dimension::OfferedBytes, 0).with(Dimension::Work, 0);
    let mut scratch = [0u8; 4];
    let mut c = open_cursor(&s, &mut scratch, simultaneous).unwrap();
    let before = state(&c);
    let r = read(&mut c, REVISION, a.start, f.wire(a.clone()), 0, 2, 2, None);
    assert!(matches!(
        failure(r),
        AccessFailure::Refused(x) if x.dimension == Dimension::Windows
    ));
    assert_eq!(state(&c), before);

    let stale = read(&mut c, REVISION + 1, a.start, f.wire(a.clone()), 0, MAX, 0, None);
    assert_eq!(failure(stale), AccessFailure::Stale);
    assert_eq!(state(&c), before);

    let mut scratch = [0u8; 4];
    let simultaneous = Meter::OPEN.with(Dimension::Seeks, 0).with(Dimension::Travel, 0).with(Dimension::Work, 0);
    let mut c = open_cursor(&s, &mut scratch, simultaneous).unwrap();
    let before = state(&c);
    let r = seek(&mut c, REVISION, 3);
    assert!(matches!(
        r, Err(AccessFailure::Refused(x)) if x.dimension == Dimension::Seeks
    ));
    assert_eq!(state(&c), before);

    let mut scratch = [0u8; 4];
    let mut c = open_cursor(&s, &mut scratch, Meter::OPEN.with(Dimension::RequestedFrames, 1).with(Dimension::OfferedBytes, 7)).unwrap();
    let r = read(&mut c, REVISION, a.start, f.wire(a.start..a.start + 8), 0, 2, 2, None);
    assert!(matches!(
        failure(r),
        AccessFailure::Refused(x) if x.dimension == Dimension::RequestedFrames
    ));
}

#[test]
fn batch_limits_do_not_reset_implicitly() {
    let f = pcm(3, 2, 16, 8);
    let s = selected(&f);
    let a = f.audio();
    let mut scratch = [0u8; 4];
    let budget = Meter::OPEN
        .with(Dimension::Windows, 1)
        .with(Dimension::RequestedFrames, 1)
        .with(Dimension::OfferedBytes, 4)
        .with(Dimension::Examined, 4)
        .with(Dimension::Work, 5);
    let mut c = open_cursor(&s, &mut scratch, budget).unwrap();
    let mut model = Cursor::begin(model_selection(&f, 4));
    let first = checked_delivery(&mut c, &mut model, &f, f.wire(a.start..a.start + 4), 1, 1);
    assert_eq!(first, f.wire(a.start..a.start + 4));
    let before = state(&c);
    let r = read(&mut c, REVISION, a.start + 4, f.wire(a.start + 4..a.start + 8), 1, 1, 1, None);
    assert!(matches!(
        failure(r),
        AccessFailure::Refused(x)
            if x.dimension == Dimension::Windows && x.used == 1
    ));
    assert_eq!(state(&c), before);
    batch(&mut c, REVISION, budget).unwrap();
    let second = checked_delivery(&mut c, &mut model, &f, f.wire(a.start + 4..a.start + 8), 1, 1);
    assert_eq!(second, f.wire(a.start + 4..a.start + 8));
}

#[test]
fn travel_budget_is_per_batch() {
    let f = pcm(3, 2, 16, 8);
    let s = selected(&f);
    let mut scratch = [0u8; 4];
    let budget = Meter::OPEN.with(Dimension::Travel, 12);
    let mut c = open_cursor(&s, &mut scratch, budget).unwrap();
    for round in 0..16 {
        let target = if round % 2 == 0 { 3 } else { 0 };
        let result = seek(&mut c, REVISION, target).unwrap();
        assert_eq!(result.usage.get(Dimension::Travel), 12);
        let opposite = if target == 0 { 3 } else { 0 };
        let failed = seek(&mut c, REVISION, opposite);
        assert!(matches!(
            failed,
            Err(AccessFailure::Refused(x))
                if x.dimension == Dimension::Travel
                    && x.used == 12
                    && x.additional == 12
        ));
        assert_eq!(state(&c), result);
        let fresh = batch(&mut c, REVISION, budget).unwrap();
        assert_eq!(fresh.usage.get(Dimension::Travel), 0);
        assert_eq!(fresh.frame, target);
    }
}

#[test]
fn refill_whole_frames_under_fixture_ceiling() {
    for channels in [1u16, 2, 16, 17, 64] {
        let f = pcm(5, channels, 8, REFILL as usize);
        let l = layout(false, channels, 48_000, 8, None).unwrap();
        let a = f.audio();
        let selection = selected(&f);
        let mut scratch = [0u8; 64];
        let mut actual = open_cursor(&selection, &mut scratch[..l.stride as usize], Meter::OPEN).unwrap();
        let mut expected = Cursor::begin(model_selection(&f, l.stride));
        let maximum = SAMPLE_CEILING / u64::from(channels);
        let mut total = 0;
        let mut windows = 0;
        let mut output = Vec::with_capacity((a.end - a.start) as usize);
        while total < REFILL {
            let count = (REFILL - total).min(maximum);
            let at = expected.required().unwrap();
            let end = at + count * u64::from(l.stride);
            let bytes = checked_delivery(&mut actual, &mut expected, &f, f.wire(at..end), count, count);
            assert_eq!(bytes, f.wire(at..end));
            assert!(count * u64::from(channels) <= SAMPLE_CEILING);
            output.extend_from_slice(&bytes);
            total += count;
            windows += 1;
        }
        assert_eq!(output, f.wire(a.clone()));
        assert_eq!(total, REFILL);
        assert_eq!(expected.required(), Ok(a.end));
        let final_state = state(&actual);
        assert_eq!(final_state.usage.get(Dimension::Windows), windows);
        assert_eq!(final_state.usage.get(Dimension::Examined), a.end - a.start);
        assert_eq!(final_state.usage.get(Dimension::Work), a.end - a.start + windows);
        assert_eq!(windows, REFILL.div_ceil(maximum));
        if channels == 17 {
            assert_eq!(windows, 2);
        }
        if channels == 64 {
            assert_eq!(windows, 4);
        }
    }
}

#[test]
fn independent_eight_cursor_overlap_wrap_and_random_seeks() {
    let f = pcm(3, 2, 24, 4096);
    let selection = selected(&f);
    let model = model_selection(&f, 6);
    let mut scratch = [[0u8; 6]; 8];
    let mut handles = scratch.iter_mut().map(|slot| open_cursor(&selection, slot, Meter::OPEN).unwrap()).collect::<Vec<_>>();
    let mut cursors = [Cursor::begin(model); 8];
    let mut seed = 0x7385_14acu32;
    let mut wraps = 0;
    for round in 0..48 {
        for i in 0..8 {
            let snapshot = handles.iter().map(state).collect::<Vec<_>>();
            let overlap = [0u64, 4, 16, 320][i % 4];
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let target = if round % 7 == 6 {
                u64::from(seed) % (4096 - 512 + 1)
            } else if round == 0 {
                i as u64 * 17
            } else {
                let proposed = cursors[i].next.saturating_sub(overlap);
                if proposed + 512 > 4096 {
                    wraps += 1;
                    0
                } else {
                    proposed
                }
            };
            let (next, distance) = cursors[i].seek(target).unwrap();
            let after = seek(&mut handles[i], REVISION, target).unwrap();
            assert_eq!(after.usage.get(Dimension::Travel) - snapshot[i].usage.get(Dimension::Travel), distance);
            cursors[i] = next;
            let start = next.required().unwrap();
            let end = start + 512 * 6;
            let bytes = checked_delivery(&mut handles[i], &mut cursors[i], &f, f.wire(start..end), 512, 512);
            assert_eq!(bytes, f.wire(start..end));
            for j in 0..8 {
                if j != i {
                    assert_eq!(state(&handles[j]), snapshot[j]);
                }
            }
        }
    }
    assert!(wraps > 0);
}

#[test]
fn independent_pending_fragments() {
    let f = pcm(7, 3, 24, 32);
    let selection = selected(&f);
    let model = model_selection(&f, 9);
    let mut scratch = [[0u8; 9]; 8];
    let mut handles = scratch.iter_mut().map(|slot| open_cursor(&selection, slot, Meter::OPEN).unwrap()).collect::<Vec<_>>();
    let mut cursors = [Cursor::begin(model); 8];
    for i in 0..8 {
        let target = i as u64 * 2;
        seek(&mut handles[i], REVISION, target).unwrap();
        cursors[i] = cursors[i].seek(target).unwrap().0;
        let at = cursors[i].required().unwrap();
        let split = i as u64 + 1;
        let b = checked_delivery(&mut handles[i], &mut cursors[i], &f, f.wire(at..at + split), 2, 2);
        assert!(b.is_empty());
    }
    for i in (0..8).rev() {
        let before = handles.iter().map(state).collect::<Vec<_>>();
        let start = cursors[i].selection.at(cursors[i].next).unwrap();
        let at = cursors[i].required().unwrap();
        let b = checked_delivery(&mut handles[i], &mut cursors[i], &f, f.wire(at..start + 18), 2, 2);
        assert_eq!(b, f.wire(start..start + 18));
        for j in 0..8 {
            if j != i {
                assert_eq!(state(&handles[j]), before[j]);
            }
        }
    }
}

#[test]
fn preserved_significant_and_float_container_bits() {
    let patterns = [0x01, 0x00, 0xc0, 0x7f, 0x00, 0x00, 0x80, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0xf8, 0x7f];
    for (fmt, stride, fact_count) in [
        (basic(3, 1, 8_000, 32), 4u16, Some(4u32)),
        (basic(3, 1, 8_000, 64), 8, Some(2)),
        (extensible(1, 8_000, 32, 20, 0, PCM), 4, None),
        (extensible(1, 8_000, 32, 32, 0, FLOAT), 4, Some(4)),
        (extensible(1, 8_000, 64, 64, 0, FLOAT), 8, Some(2)),
    ] {
        let f = simple(1, fmt, &patterns, fact_count);
        let s = selected(&f);
        let mut scratch = [0u8; 8];
        let mut c = open_cursor(&s, &mut scratch[..stride as usize], Meter::OPEN).unwrap();
        let mut model = Cursor::begin(model_selection(&f, stride));
        let a = f.audio();
        let count = 16 / u64::from(stride);
        let first = checked_delivery(&mut c, &mut model, &f, f.wire(a.start..a.start + 1), count, count);
        assert!(first.is_empty());
        let contents = checked_delivery(&mut c, &mut model, &f, f.wire(a.start + 1..a.end), count, count);
        assert_eq!(contents, patterns);
    }
}
