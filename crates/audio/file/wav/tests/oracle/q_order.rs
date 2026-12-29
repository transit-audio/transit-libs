// Independent ordered-finding acceptance cases.
//
// Expected sequences derive from wire coordinates, the independently
// established proof events and the specified diagnostic ordering.
//
// A duplicate disagreement identifies the contradicted extended field.
// A noncanonical marker identifies its own inline declaration.
// A count disagreement with a literal fact identifies the extended count.
//
// No subject finding sequence determines the expected diagnostic order.

use super::q_adapter::*;
use super::q_binding::*;
use super::q_fixtures::*;
use super::q_model::*;

// Relative coordinates in the extended fixtures without table entries.
//
// Outer marker                [4,8)
// Leading ds64 header         [12,20)
// Dedicated form size         [20,28)
// Dedicated data size         [28,36)
// RF64 count or BW64 reserve  [36,44)
// Table count                 [44,48)
// Format header               [48,56)
// Basic format payload        [56,72)
// Optional fact header        [72,80)
// Optional fact count         [80,84)
// Data size with fact         [88,92)
// Data size without fact      [76,80)
//
// The ordinary PCM fixture has two channels and two stored bytes per
// channel. Twelve data bytes establish three integral frames.

const OUTER_AT: u64 = 4;
const FORM64_AT: u64 = 20;
const DATA64_AT: u64 = 28;
const COUNT_AT: u64 = 36;
const FORMAT_AT: u64 = 56;
const FACT_AT: u64 = 80;
const DATA_WITH_FACT: u64 = 88;
const DATA_WITHOUT_FACT: u64 = 76;

const INLINE_BYTES: u32 = 12;
const CONFLICTING_BYTES: u64 = 16;
const FRAME_COUNT: u64 = 3;

type Expected = (&'static str, u64);

fn inline_image(family: Family, count_space: u64, fact_value: Option<u32>, dedicated_bytes: u64) -> Image {
    let mut image = extended(family, count_space, &[], &[], fact_value);

    let data_size_at = if fact_value.is_some() { DATA_WITH_FACT } else { DATA_WITHOUT_FACT };

    assert_eq!(image.base, 17);
    assert_eq!(image.audio().start, image.base + data_size_at + 4);
    assert_eq!(image.audio().end - image.audio().start, 12);

    u32_at(&mut image.bytes, usize::try_from(data_size_at).unwrap(), INLINE_BYTES);
    u64_at(&mut image.bytes, 28, dedicated_bytes);

    // Only declarations change. Physical placement remains unchanged.
    assert_eq!(&image.bytes[28..36], &dedicated_bytes.to_le_bytes());
    assert_eq!(&image.bytes[36..44], &count_space.to_le_bytes());

    if let Some(n) = fact_value {
        assert_eq!(&image.bytes[80..84], &n.to_le_bytes());
    }

    image
}

fn actual_sequence(r: &Snapshot) -> Vec<Expected> {
    r.findings.iter().map(|f| (f.reason, f.at)).collect()
}

fn assert_sequence(r: &Snapshot, expected: &[Expected]) {
    assert_eq!(actual_sequence(r), expected, "unexpected ordered findings, full observations {:?}", r.findings);
}

fn assert_accounting(r: &Snapshot) {
    assert_eq!(r.input_error, None);
    assert_eq!(r.total, r.omitted.checked_add(u64::try_from(r.findings.len()).unwrap()).unwrap());
    assert_eq!(r.usage.get(Dimension::Findings), r.total);
    assert!(r.usage.get(Dimension::Work) >= r.total);

    if r.total != 0 || r.omitted != 0 || r.status != Status::Complete {
        assert!(!r.clean);
    }
}

fn assert_prefix(r: &Snapshot, expected: &[Expected], capacity: usize) {
    assert_accounting(r);

    let retained = capacity.min(expected.len());
    let omitted = expected.len() - retained;

    assert_sequence(r, &expected[..retained]);
    assert_eq!(r.findings.len(), retained);
    assert_eq!(r.total, expected.len() as u64);
    assert_eq!(r.omitted, omitted as u64);
}

fn assert_complete_prefix(r: &Snapshot, expected: &[Expected], capacity: usize) {
    assert_prefix(r, expected, capacity);
    assert_eq!(r.status, Status::Complete);
    assert_eq!(r.clean, expected.is_empty());
}

fn assert_inline_evidence(r: &Snapshot, image: &Image, count_space: u64, raw_fact: Option<u32>, dedicated_bytes: u64) {
    let base = image.base;
    let size_at = base + if raw_fact.is_some() { DATA_WITH_FACT } else { DATA_WITHOUT_FACT };
    let audio = image.audio();

    assert_eq!(r.evidence.extended.data, Some((base + DATA64_AT, dedicated_bytes)));
    assert_eq!(r.evidence.extended.form, Some((base + FORM64_AT, image.end() - base - 8)));
    assert_eq!(r.evidence.form, Some(base..image.end()));
    assert_eq!(r.evidence.audio, Some(audio.clone()));
    assert_eq!(r.evidence.proved_audio, Some(audio.clone()));
    assert_eq!(r.evidence.declared_frames, Some(Frames { whole: FRAME_COUNT, remainder: 0 }));
    assert_eq!(r.evidence.proved_frames, r.evidence.declared_frames);

    let data = r.record(*b"data", 0);
    assert_eq!(data.inline, Some((size_at, INLINE_BYTES)));
    assert_eq!(data.size, Some((u64::from(INLINE_BYTES), Origin::Inline(size_at))));
    assert_eq!(data.payload, Some(audio.clone()));
    assert_eq!(data.proved, Some(audio.clone()));

    match image.family {
        Family::Rf64 => {
            assert_eq!(r.evidence.extended.count, Some((base + COUNT_AT, count_space)));
            assert_eq!(r.evidence.extended.reserved, None);
        }
        Family::Bw64 => {
            assert_eq!(r.evidence.extended.count, None);
            assert_eq!(r.evidence.extended.reserved, Some(base + COUNT_AT..base + COUNT_AT + 8));
        }
        Family::Riff => panic!("extended fixture required"),
    }

    if let Some(raw) = raw_fact {
        let fact = r.record(*b"fact", 0);
        assert_eq!(fact.fact, Some((base + FACT_AT, raw)));
        if raw != ESC {
            assert_eq!(fact.fact_resolved, Some(u64::from(raw)));
        }
    }

    for need in &r.needs {
        if let InputNeed::Bytes(request) = need {
            assert!(!intersects(request, &audio));
        }
    }
    for submitted in &r.submitted {
        assert!(!intersects(submitted, &audio));
    }
}

fn capacities(plan: &Plan<'_>, expected: &[Expected]) -> Snapshot {
    let reference = inspect(plan);
    assert_complete_prefix(&reference, expected, plan.findings);

    for capacity in 0..=expected.len() + 2 {
        let mut p = plan.clone();
        p.findings = capacity;
        let r = inspect(&p);

        assert_complete_prefix(&r, expected, capacity);

        // Findings storage exhaustion cannot alter structural progress,
        // submission history or accounting for omitted findings.
        assert_eq!(r.evidence, reference.evidence);
        assert_eq!(r.status, reference.status);
        assert_eq!(r.usage, reference.usage);
        assert_eq!(r.needs, reference.needs);
        assert_eq!(r.submitted, reference.submitted);
        assert_eq!(r.confirmed, reference.confirmed);

        let retained = capacity.min(expected.len());
        assert_eq!(r.findings, reference.findings[..retained]);
    }

    reference
}

fn check_split(plan: &Plan<'_>, reference: &Snapshot, expected: &[Expected], windows: Vec<core::ops::Range<u64>>, capacity: usize) {
    let mut p = plan.clone();
    p.windows = Some(windows);
    p.findings = capacity;

    let r = inspect(&p);
    assert_complete_prefix(&r, expected, capacity);
    assert_eq!(r.evidence, reference.evidence);
    assert_eq!(r.status, reference.status);

    let retained = capacity.min(expected.len());
    assert_eq!(r.findings, reference.findings[..retained]);

    assert_eq!(r.usage.get(Dimension::Windows), r.submitted.len() as u64);
}

fn split_schedules(image: &Image, expected: &[Expected], reference: &Snapshot) {
    let plan = Plan::guarded(image);

    // Every physical cut includes the interior of each multibyte field.
    for cut in image.base..=image.end() {
        check_split(&plan, reference, expected, cuts(image.base, image.end(), cut), expected.len() + 1);
    }

    for step in [1, 2, 3, 5, 7, 11, 17] {
        for capacity in [0, 1, expected.len().saturating_sub(1), expected.len()] {
            check_split(&plan, reference, expected, schedule(image.base, image.end(), step), capacity);
        }
    }
}

fn assert_finding_refusal(r: &Snapshot, expected: &[Expected], ceiling: usize, capacity: usize) {
    assert_accounting(r);
    assert!(ceiling < expected.len());

    let Status::Refused(refusal) = &r.status else {
        panic!("missing findings refusal at ceiling {ceiling}, observed {:?}", r.status);
    };

    assert_eq!(refusal.dimension, Dimension::Findings);
    assert_eq!(refusal.ceiling, ceiling as u64);
    assert_eq!(refusal.used, ceiling as u64);
    assert_eq!(refusal.additional, 1);
    assert!(!refusal.storage);
    assert!(!r.clean);

    let retained = capacity.min(ceiling);
    assert_eq!(r.total, ceiling as u64);
    assert_eq!(r.omitted, (ceiling - retained) as u64);
    assert_sequence(r, &expected[..retained]);
    assert_eq!(r.findings.len(), retained);
    assert_ne!(r.evidence.scope, "Finished");
}

fn finding_ceilings(plan: &Plan<'_>, expected: &[Expected], reference: &Snapshot) {
    assert!(!expected.is_empty());

    for ceiling in 0..=expected.len() {
        let mut baseline_stop = None;

        for capacity in [0, 1, expected.len() + 1] {
            let mut p = plan.clone();
            p.findings = capacity;
            p.limits.set(Dimension::Findings, ceiling as u64);

            let r = inspect(&p);

            if ceiling == expected.len() {
                assert_complete_prefix(&r, expected, capacity);
                assert_eq!(r.evidence, reference.evidence);
                assert_eq!(r.usage, reference.usage);
                continue;
            }

            assert_finding_refusal(&r, expected, ceiling, capacity);

            let retained = capacity.min(ceiling);
            assert_eq!(r.findings, reference.findings[..retained]);

            // The original family and outer size have already been
            // observed in every fixture using this helper.
            assert_eq!(r.evidence.family, reference.evidence.family);
            assert_eq!(r.evidence.inline, reference.evidence.inline);
            assert!(r.evidence.stop <= reference.evidence.form.as_ref().unwrap().end);

            // A different destination capacity must leave the exact
            // same refusal, stop offset and unchecked scope.
            let stop = (r.status.clone(), r.evidence.clone(), r.usage, r.needs.clone(), r.submitted.clone());
            if let Some(first) = &baseline_stop {
                assert_eq!(&stop, first);
            } else {
                baseline_stop = Some(stop);
            }
        }
    }
}

fn work_ceilings(plan: &Plan<'_>, expected: &[Expected], reference: &Snapshot) {
    let work = reference.usage.get(Dimension::Work);
    assert!(work > 0);

    for capacity in [0, 1, expected.len() + 1] {
        let mut exact = plan.clone();
        exact.findings = capacity;
        exact.limits.set(Dimension::Work, work);

        let admitted = inspect(&exact);
        assert_complete_prefix(&admitted, expected, capacity);
        assert_eq!(admitted.evidence, reference.evidence);
        assert_eq!(admitted.usage, reference.usage);

        let mut short = exact.clone();
        short.limits.set(Dimension::Work, work - 1);
        let r = inspect(&short);
        assert_accounting(&r);

        let Status::Refused(refusal) = &r.status else {
            panic!("missing one-short work refusal, observed {:?}", r.status);
        };
        assert_eq!(refusal.dimension, Dimension::Work);
        assert_eq!(refusal.ceiling, work - 1);
        assert_eq!(refusal.used, r.usage.get(Dimension::Work));
        assert!(refusal.additional > 0);
        assert!(refusal.used.checked_add(refusal.additional).unwrap() > work - 1);
        assert!(!refusal.storage);
        assert!(!r.clean);

        let established = usize::try_from(r.total).unwrap();
        assert!(established <= expected.len());
        let retained = capacity.min(established);
        assert_sequence(&r, &expected[..retained]);
        assert_eq!(r.findings, reference.findings[..retained]);
        assert_eq!(r.omitted, (established - retained) as u64);
    }
}

fn split_finding_stops(image: &Image, expected: &[Expected]) {
    for step in [1, 3, 7] {
        for ceiling in 0..expected.len() {
            let mut baseline_stop = None;

            for capacity in [0, 1, expected.len()] {
                let mut p = Plan::guarded(image);
                p.windows = Some(schedule(image.base, image.end(), step));
                p.findings = capacity;
                p.limits.set(Dimension::Findings, ceiling as u64);

                let r = inspect(&p);
                assert_finding_refusal(&r, expected, ceiling, capacity);

                let stop = (r.status.clone(), r.evidence.clone(), r.usage, r.submitted.clone());

                if let Some(first) = &baseline_stop {
                    assert_eq!(&stop, first);
                } else {
                    baseline_stop = Some(stop);
                }
            }
        }
    }
}

fn exercise_complete_order(image: &Image, expected: &[Expected]) -> Snapshot {
    let plan = Plan::guarded(image);
    let reference = capacities(&plan, expected);

    split_schedules(image, expected, &reference);

    if !expected.is_empty() {
        finding_ceilings(&plan, expected, &reference);
        work_ceilings(&plan, expected, &reference);
        split_finding_stops(image, expected);
    }

    reference
}

fn exercise_order(image: &Image, count_space: u64, raw_fact: Option<u32>, dedicated_bytes: u64, expected: &[Expected]) -> Snapshot {
    let reference = exercise_complete_order(image, expected);

    assert_inline_evidence(&reference, image, count_space, raw_fact, dedicated_bytes);

    reference
}

fn assert_number_pair(r: &Snapshot, why: &str, observed: u64, required: u64) {
    let finding = r.finding(why);
    assert_eq!(finding.observed, ObservedValue::Number(observed));
    assert_eq!(finding.required, ObservedValue::Number(required));
}

#[test]
fn inline_data_conflict_precedes_marker_by_extended_field_offset() {
    for family in [Family::Rf64, Family::Bw64] {
        let image = inline_image(family, FRAME_COUNT, None, CONFLICTING_BYTES);
        let b = image.base;

        // Both proofs become available when the inline data size
        // completes. The contradicted dedicated declaration precedes
        // the marker in the original wire image.
        let expected = [("DataConflict", b + DATA64_AT), ("DataMarker", b + DATA_WITHOUT_FACT)];

        let r = exercise_order(&image, FRAME_COUNT, None, CONFLICTING_BYTES, &expected);

        assert_number_pair(&r, "DataConflict", CONFLICTING_BYTES, u64::from(INLINE_BYTES));
        assert_number_pair(&r, "DataMarker", u64::from(INLINE_BYTES), u64::from(ESC));
    }
}

#[test]
fn matching_inline_duplicate_still_has_marker_finding() {
    for family in [Family::Rf64, Family::Bw64] {
        let image = inline_image(family, FRAME_COUNT, None, u64::from(INLINE_BYTES));

        let expected = [("DataMarker", image.base + DATA_WITHOUT_FACT)];

        let reference = exercise_order(&image, FRAME_COUNT, None, u64::from(INLINE_BYTES), &expected);

        reference.forbid("DataConflict");
    }
}

#[test]
fn rf64_simultaneous_fields_sort_by_original_offending_offsets() {
    let image = inline_image(Family::Rf64, 7, Some(7), CONFLICTING_BYTES);
    let b = image.base;

    // Both count declarations agree. Their independent disagreements
    // with three integral frames become provable at the data size.
    // The dedicated data conflict is earlier than both count fields.
    let expected =
        [("DataConflict", b + DATA64_AT), ("ExtendedFrames", b + COUNT_AT), ("FactFrames", b + FACT_AT), ("DataMarker", b + DATA_WITH_FACT)];

    let r = exercise_order(&image, 7, Some(7), CONFLICTING_BYTES, &expected);

    r.forbid("CountConflict");
    assert_number_pair(&r, "ExtendedFrames", 7, FRAME_COUNT);
    assert_number_pair(&r, "FactFrames", 7, FRAME_COUNT);
}

#[test]
fn bw64_reserved_space_never_enters_simultaneous_count_order() {
    let image = inline_image(Family::Bw64, 7, Some(7), CONFLICTING_BYTES);
    let b = image.base;

    let expected = [("DataConflict", b + DATA64_AT), ("FactFrames", b + FACT_AT), ("DataMarker", b + DATA_WITH_FACT)];

    let r = exercise_order(&image, 7, Some(7), CONFLICTING_BYTES, &expected);

    r.forbid("ExtendedFrames");
    r.forbid("CountConflict");
    r.forbid("UnresolvedFact");
    assert!(r.findings.iter().all(|f| f.at != b + COUNT_AT));
}

#[test]
fn earlier_rf64_count_conflict_remains_before_later_proofs() {
    let image = inline_image(Family::Rf64, 7, Some(5), CONFLICTING_BYTES);
    let b = image.base;

    // A literal fact contradicts the already established extended count.
    // That proof precedes availability of the data header.
    //
    // The later data conflict identifies an earlier extended field.
    // It cannot displace the already reported count disagreement.
    let expected = [
        ("CountConflict", b + COUNT_AT),
        ("DataConflict", b + DATA64_AT),
        ("ExtendedFrames", b + COUNT_AT),
        ("FactFrames", b + FACT_AT),
        ("DataMarker", b + DATA_WITH_FACT),
    ];

    let mut prefix = Plan::guarded(&image);
    let fact_end = b + FACT_AT + 4;
    prefix.windows = Some(std::iter::once(b..fact_end).collect());

    let earlier = inspect(&prefix);
    assert_accounting(&earlier);
    assert!(matches!(earlier.status, Status::Need(InputNeed::Bytes(_))));
    assert_sequence(&earlier, &expected[..1]);
    assert_eq!(earlier.total, 1);
    assert_eq!(earlier.omitted, 0);
    assert_eq!(earlier.evidence.extended.count, Some((b + COUNT_AT, 7)));
    assert_eq!(earlier.record(*b"fact", 0).fact, Some((b + FACT_AT, 5)));
    assert_eq!(earlier.evidence.audio, None);
    assert_number_pair(&earlier, "CountConflict", 7, 5);

    earlier.forbid("ExtendedFrames");
    earlier.forbid("FactFrames");
    earlier.forbid("DataMarker");
    earlier.forbid("DataConflict");
    earlier.forbid("MissingData");

    let full = exercise_order(&image, 7, Some(5), CONFLICTING_BYTES, &expected);

    assert_eq!(full.findings[0], earlier.findings[0]);
    assert_number_pair(&full, "CountConflict", 7, 5);
    assert_number_pair(&full, "ExtendedFrames", 7, FRAME_COUNT);
    assert_number_pair(&full, "FactFrames", 5, FRAME_COUNT);
}

#[test]
fn rf64_and_bw64_identical_nonzero_spaces_have_distinct_effects() {
    let rf = inline_image(Family::Rf64, 9, None, CONFLICTING_BYTES);
    let bw = inline_image(Family::Bw64, 9, None, CONFLICTING_BYTES);

    assert_eq!(rf.base, bw.base);
    assert_eq!(&rf.bytes[4..], &bw.bytes[4..]);
    assert_eq!(&rf.bytes[36..44], &9u64.to_le_bytes());

    let b = rf.base;
    let rf_expected = [("DataConflict", b + DATA64_AT), ("ExtendedFrames", b + COUNT_AT), ("DataMarker", b + DATA_WITHOUT_FACT)];
    let bw_expected = [("DataConflict", b + DATA64_AT), ("DataMarker", b + DATA_WITHOUT_FACT)];

    let a = exercise_order(&rf, 9, None, CONFLICTING_BYTES, &rf_expected);
    let z = exercise_order(&bw, 9, None, CONFLICTING_BYTES, &bw_expected);

    assert_eq!(a.evidence.declared_frames, z.evidence.declared_frames);
    assert_eq!(a.evidence.proved_frames, z.evidence.proved_frames);
    assert_eq!(a.evidence.audio, z.evidence.audio);
    assert_eq!(a.total, z.total + 1);
    assert_eq!(a.findings[0], z.findings[0]);
    assert_eq!(a.findings[2], z.findings[1]);

    z.forbid("ExtendedFrames");
    z.forbid("CountConflict");
}

#[test]
fn rf64_zero_sample_count_is_literal_for_nonempty_pcm() {
    let rf = extended(Family::Rf64, 0, &[], &[], None);
    let bw = extended(Family::Bw64, 0, &[], &[], None);

    assert_eq!(&rf.bytes[4..], &bw.bytes[4..]);
    assert_eq!(&rf.bytes[36..44], &[0u8; 8]);

    let rf_expected = [("ExtendedFrames", rf.base + COUNT_AT)];

    let rf_report = exercise_complete_order(&rf, &rf_expected);

    assert_eq!(rf_report.evidence.extended.count, Some((rf.base + COUNT_AT, 0)));
    assert_eq!(rf_report.evidence.extended.reserved, None);
    assert_eq!(rf_report.evidence.declared_frames, Some(Frames { whole: FRAME_COUNT, remainder: 0 }));
    assert_eq!(rf_report.evidence.proved_frames, rf_report.evidence.declared_frames);

    assert_number_pair(&rf_report, "ExtendedFrames", 0, FRAME_COUNT);

    rf_report.forbid("MissingFact");
    rf_report.forbid("UnresolvedFact");
    rf_report.forbid("CountConflict");
    rf_report.forbid("DataMarker");
    rf_report.forbid("DataConflict");

    let bw_report = exercise_complete_order(&bw, &[]);
    assert!(bw_report.clean);
    assert_eq!(bw_report.evidence.extended.count, None);
    assert_eq!(bw_report.evidence.extended.reserved, Some(bw.base + COUNT_AT..bw.base + COUNT_AT + 8));
    assert_eq!(bw_report.evidence.declared_frames, rf_report.evidence.declared_frames);
    assert_eq!(bw_report.evidence.proved_frames, rf_report.evidence.proved_frames);
    bw_report.forbid("ExtendedFrames");
}

#[test]
fn rf64_zero_and_matching_zero_fact_remain_independent_findings() {
    let image = inline_image(Family::Rf64, 0, Some(0), CONFLICTING_BYTES);
    let b = image.base;

    let expected =
        [("DataConflict", b + DATA64_AT), ("ExtendedFrames", b + COUNT_AT), ("FactFrames", b + FACT_AT), ("DataMarker", b + DATA_WITH_FACT)];

    let r = exercise_order(&image, 0, Some(0), CONFLICTING_BYTES, &expected);

    r.forbid("CountConflict");

    for why in ["ExtendedFrames", "FactFrames"] {
        assert_number_pair(&r, why, 0, FRAME_COUNT);
    }
}

#[test]
fn rf64_zero_count_agrees_with_empty_pcm() {
    let mut image = extended(Family::Rf64, 0, &[], &[], None);

    let payload = image.audio();
    let start = image.relative(payload.start);
    image.bytes.truncate(start);

    let resolved_form = image.bytes.len() as u64 - 8;
    u64_at(&mut image.bytes, 20, resolved_form);
    u64_at(&mut image.bytes, 28, 0);

    let data_index = image.chunks.len() - 1;
    image.chunks[data_index].payload = payload.start..payload.start;
    image.chunks[data_index].pad = None;

    let r = exercise_complete_order(&image, &[]);
    assert!(r.clean);
    assert_eq!(r.evidence.extended.count, Some((image.base + COUNT_AT, 0)));
    assert_eq!(r.evidence.extended.data, Some((image.base + DATA64_AT, 0)));
    assert_eq!(r.evidence.audio, Some(payload.start..payload.start));
    assert_eq!(r.evidence.declared_frames, Some(Frames { whole: 0, remainder: 0 }));
    assert_eq!(r.evidence.proved_frames, r.evidence.declared_frames);
    r.forbid("ExtendedFrames");
}

fn incomplete_inline_image(family: Family, bytes: u32, dedicated: u64) -> Image {
    assert!((9..=11).contains(&bytes));

    // The integral prefix has two frames. The count space is set to
    // two for RF64. BW64 receives the identical physical bytes.
    let mut image = inline_image(family, 2, None, dedicated);

    let index = image.chunks.len() - 1;
    let start = image.chunks[index].payload.start;
    let end = start + u64::from(bytes);
    let padded_end = end + u64::from(bytes & 1);

    let length = image.relative(padded_end);
    image.bytes.truncate(length);
    u32_at(&mut image.bytes, DATA_WITHOUT_FACT as usize, bytes);

    let form_size = image.bytes.len() as u64 - 8;
    u64_at(&mut image.bytes, FORM64_AT as usize, form_size);

    image.chunks[index].raw = bytes;
    image.chunks[index].origin = Origin::Inline(image.base + DATA_WITHOUT_FACT);
    image.chunks[index].payload = start..end;
    image.chunks[index].pad = (bytes & 1 != 0).then_some(end..padded_end);

    assert_eq!(image.end(), padded_end);
    assert_eq!(image.audio(), start..end);

    image
}

#[test]
fn same_offset_data_marker_then_incomplete_last_frame() {
    for family in [Family::Rf64, Family::Bw64] {
        for bytes in [9u32, 10, 11] {
            let image = incomplete_inline_image(family, bytes, u64::from(bytes));
            let at = image.base + DATA_WITHOUT_FACT;

            // The inline marker is noncanonical under condition group 2.
            // The incomplete frame is established under condition group 7.
            // Both proofs identify the same inline size field.
            let expected = [("DataMarker", at), ("IncompleteFrame", at)];

            let r = exercise_complete_order(&image, &expected);

            assert_eq!(r.evidence.declared_frames, Some(Frames { whole: 2, remainder: u64::from(bytes - 8) }));
            assert_eq!(r.evidence.proved_frames, r.evidence.declared_frames);

            let data = r.record(*b"data", 0);
            assert_eq!(data.inline, Some((at, bytes)));
            assert_eq!(data.size, Some((u64::from(bytes), Origin::Inline(at))));
            assert_eq!(data.payload, Some(image.audio()));
            assert_eq!(data.proved, Some(image.audio()));

            r.forbid("DataConflict");
            r.forbid("ExtendedFrames");
            r.forbid("FactFrames");

            assert_number_pair(&r, "DataMarker", u64::from(bytes), u64::from(ESC));
        }
    }
}

#[test]
fn extended_conflict_precedes_genuine_same_offset_pair() {
    for family in [Family::Rf64, Family::Bw64] {
        let image = incomplete_inline_image(family, 11, CONFLICTING_BYTES);
        let b = image.base;
        let at = b + DATA_WITHOUT_FACT;

        let expected = [("DataConflict", b + DATA64_AT), ("DataMarker", at), ("IncompleteFrame", at)];

        let r = exercise_complete_order(&image, &expected);

        assert_number_pair(&r, "DataConflict", CONFLICTING_BYTES, 11);
        assert_eq!(r.evidence.extended.data, Some((b + DATA64_AT, CONFLICTING_BYTES)));
        assert_eq!(r.evidence.declared_frames, Some(Frames { whole: 2, remainder: 3 }));
        assert_eq!(r.evidence.proved_frames, r.evidence.declared_frames);

        let data = r.record(*b"data", 0);
        assert_eq!(data.pad, Some(image.audio().end..image.audio().end + 1));
        assert!(data.pad_proved);

        r.forbid("MissingPad");
        r.forbid("ExtendedFrames");
    }
}

#[test]
fn findings_ceiling_and_destination_are_independent_inside_tie() {
    let image = incomplete_inline_image(Family::Bw64, 11, CONFLICTING_BYTES);
    let b = image.base;
    let at = b + DATA_WITHOUT_FACT;

    let expected = [("DataConflict", b + DATA64_AT), ("DataMarker", at), ("IncompleteFrame", at)];

    // Admit the earlier extended conflict and the first member of the
    // tie. Refuse the incomplete-frame finding at the same wire offset.
    let mut full = Plan::guarded(&image);
    full.findings = 3;
    full.limits.set(Dimension::Findings, 2);

    let retained = inspect(&full);
    assert_finding_refusal(&retained, &expected, 2, 3);
    assert_eq!(retained.omitted, 0);
    assert_eq!(retained.evidence.extended.data, Some((b + DATA64_AT, CONFLICTING_BYTES)));

    let data = retained.record(*b"data", 0);
    assert_eq!(data.inline, Some((at, 11)));
    assert_eq!(data.size, Some((11, Origin::Inline(at))));

    for capacity in [0, 1, 2, 3, 5] {
        let mut p = full.clone();
        p.findings = capacity;
        let r = inspect(&p);

        assert_finding_refusal(&r, &expected, 2, capacity);
        assert_eq!(r.status, retained.status);
        assert_eq!(r.evidence, retained.evidence);
        assert_eq!(r.usage, retained.usage);
        assert_eq!(r.needs, retained.needs);
        assert_eq!(r.submitted, retained.submitted);
    }

    // With one more authorized finding the walk completes, including
    // when the destination cannot retain any of the three conditions.
    let mut exact = full;
    exact.findings = 0;
    exact.limits.set(Dimension::Findings, 3);

    let completed = inspect(&exact);
    assert_complete_prefix(&completed, &expected, 0);
    assert_eq!(completed.omitted, 3);
}

#[test]
fn outer_inline_marker_and_extended_form_conflict_keep_distinct_fields() {
    for family in [Family::Rf64, Family::Bw64] {
        let mut image = extended(family, 3, &[], &[], None);
        let b = image.base;
        let inline = u32::try_from(image.bytes.len() - 8).unwrap();
        let contradicted = u64::from(inline) + 8;

        u32_at(&mut image.bytes, OUTER_AT as usize, inline);
        u64_at(&mut image.bytes, FORM64_AT as usize, contradicted);

        // The marker becomes provable before the dedicated form value.
        // The later conflict identifies the dedicated field.
        let expected = [("OuterMarker", b + OUTER_AT), ("FormConflict", b + FORM64_AT)];

        let r = exercise_complete_order(&image, &expected);

        assert_eq!(r.evidence.inline, Some((b + OUTER_AT, inline)));
        assert_eq!(r.evidence.extended.form, Some((b + FORM64_AT, contradicted)));
        assert_eq!(r.evidence.size, Some((u64::from(inline), Origin::Inline(b + OUTER_AT))));
        assert_eq!(r.evidence.form, Some(b..image.end()));

        assert_number_pair(&r, "FormConflict", contradicted, u64::from(inline));
        assert_number_pair(&r, "OuterMarker", u64::from(inline), u64::from(ESC));

        r.forbid("FormPastEnd");
        r.forbid("Trailer");
    }
}

#[test]
fn outer_and_data_conflicts_preserve_distinct_proof_groups() {
    for family in [Family::Rf64, Family::Bw64] {
        let mut image = inline_image(family, FRAME_COUNT, None, CONFLICTING_BYTES);
        let b = image.base;
        let inline = u32::try_from(image.bytes.len() - 8).unwrap();

        u32_at(&mut image.bytes, OUTER_AT as usize, inline);
        u64_at(&mut image.bytes, FORM64_AT as usize, u64::from(inline) + 2);

        let expected =
            [("OuterMarker", b + OUTER_AT), ("FormConflict", b + FORM64_AT), ("DataConflict", b + DATA64_AT), ("DataMarker", b + DATA_WITHOUT_FACT)];

        let r = exercise_complete_order(&image, &expected);

        assert_eq!(r.evidence.form, Some(b..image.end()));
        assert_eq!(r.evidence.audio, Some(image.audio()));
        assert_eq!(r.evidence.extended.form, Some((b + FORM64_AT, u64::from(inline) + 2)));
        assert_eq!(r.evidence.extended.data, Some((b + DATA64_AT, CONFLICTING_BYTES)));
    }
}

#[test]
fn malformed_small_extended_form_size_at_dedicated_field() {
    for family in [Family::Rf64, Family::Bw64] {
        for declared in 0u64..4 {
            let mut image = extended(family, 3, &[], &[], None);
            let b = image.base;
            u64_at(&mut image.bytes, FORM64_AT as usize, declared);

            // The leading ds64 header starts at relative offset 12.
            // Its inline size field at 16 declares 28 payload bytes.
            // The child therefore ends at relative offset 48.
            let child_size_at = b + 16;
            let child_end = b + 48;
            let form_end = b + 8 + declared;
            let proof_end = b + FORM64_AT + 8;

            assert_eq!(&image.bytes[16..20], &28u32.to_le_bytes());
            assert_eq!(image.chunks[0].payload.end, child_end);
            assert!(child_end > form_end);
            assert!(declared < 4);

            // Unknown storage end excludes a trailer or confirmed
            // truncation diagnosis based on the backing fixture.
            let mut proof = Plan::dense(&image);
            proof.end = None;
            proof.windows = Some(std::iter::once(b..proof_end).collect());

            // Until the dedicated form field completes, the resolved
            // form boundary is unknown. Neither violation is proved.
            for available in 0..8 {
                let end = b + FORM64_AT + available;
                let mut p = proof.clone();
                p.windows = Some(std::iter::once(b..end).collect());
                let r = inspect(&p);

                assert_accounting(&r);
                assert_sequence(&r, &[]);
                assert_eq!(r.total, 0);
                assert_eq!(r.omitted, 0);
                assert_eq!(r.evidence.extended.form, None);
                assert!(!r.clean);
            }

            // The eighth dedicated size byte simultaneously proves
            // that the child overruns the resolved form and that the
            // resolved form size is below four.
            //
            // The offending child size field precedes the dedicated
            // form size field, so ChildOverrun is reported first.
            let expected = [("ChildOverrun", child_size_at), ("SmallForm", b + FORM64_AT)];

            let reference = inspect(&proof);
            assert_prefix(&reference, &expected, proof.findings);
            assert_eq!(reference.evidence.extended.form, Some((b + FORM64_AT, declared)));
            assert_eq!(reference.evidence.inline, Some((b + OUTER_AT, ESC)));
            assert_eq!(reference.record(*b"ds64", 0).inline, Some((child_size_at, 28)));
            assert_number_pair(&reference, "SmallForm", declared, 4);
            assert!(!reference.clean);

            reference.forbid("Trailer");
            reference.forbid("FormPastEnd");
            reference.forbid("MissingFormat");
            reference.forbid("MissingData");
            reference.forbid("UnusedEntry");

            for capacity in 0..=expected.len() + 2 {
                let mut p = proof.clone();
                p.findings = capacity;
                let r = inspect(&p);

                assert_prefix(&r, &expected, capacity);
                assert_eq!(r.status, reference.status);
                assert_eq!(r.evidence, reference.evidence);
                assert_eq!(r.usage, reference.usage);
                assert_eq!(r.needs, reference.needs);
                assert_eq!(r.submitted, reference.submitted);
                assert_eq!(r.findings, reference.findings[..capacity.min(expected.len())]);

                for step in [1, 2, 3, 5, 7] {
                    let mut split = p.clone();
                    split.windows = Some(schedule(b, proof_end, step));
                    let result = inspect(&split);

                    assert_prefix(&result, &expected, capacity);
                    assert_eq!(result.status, reference.status);
                    assert_eq!(result.evidence, reference.evidence);
                    assert_eq!(result.findings, r.findings);
                }
            }

            // A zero ceiling refuses the child overrun. A ceiling of
            // one admits that finding and refuses the small form.
            // A ceiling of two admits both independent conditions.
            for ceiling in 0..=expected.len() {
                for step in [1, 3, 7, proof_end - b] {
                    let mut baseline_stop = None;

                    for capacity in [0, 1, 2, 3] {
                        let mut p = proof.clone();
                        p.windows = Some(schedule(b, proof_end, step));
                        p.findings = capacity;
                        p.limits.set(Dimension::Findings, ceiling as u64);

                        let r = inspect(&p);

                        if ceiling == expected.len() {
                            assert_prefix(&r, &expected, capacity);
                            assert_eq!(r.status, reference.status);
                            assert_eq!(r.evidence, reference.evidence);
                        } else {
                            assert_finding_refusal(&r, &expected, ceiling, capacity);
                        }

                        assert_eq!(r.evidence.extended.form, Some((b + FORM64_AT, declared)));
                        assert_eq!(r.record(*b"ds64", 0).inline, Some((child_size_at, 28)));

                        let retained = capacity.min(ceiling);
                        assert_eq!(r.findings, reference.findings[..retained]);
                        assert_eq!(r.total, ceiling as u64);
                        assert_eq!(r.omitted, (ceiling - retained) as u64);
                        assert!(!r.clean);

                        let stop = (r.status.clone(), r.evidence.clone(), r.usage, r.needs.clone(), r.submitted.clone());

                        if let Some(first) = &baseline_stop {
                            assert_eq!(&stop, first);
                        } else {
                            baseline_stop = Some(stop);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn layout_mismatches_sort_by_byte_rate_then_alignment() {
    for family in [Family::Rf64, Family::Bw64] {
        let mut image = extended(family, 3, &[], &[], None);
        let fmt = image.base + FORMAT_AT;

        // Two channels of sixteen-bit PCM establish stride four.
        // At 8,000 Hz the required byte rate is 32,000.
        // The contradictory inline values are independent observations.
        u32_at(&mut image.bytes, 64, 31_999);
        u16_at(&mut image.bytes, 68, 3);

        let expected = [("ByteRateMismatch", fmt + 8), ("AlignmentMismatch", fmt + 12)];

        let r = exercise_complete_order(&image, &expected);

        assert_number_pair(&r, "ByteRateMismatch", 31_999, 32_000);
        assert_number_pair(&r, "AlignmentMismatch", 3, 4);

        let format = r.record(*b"fmt ", 0);
        assert!(format.fields.iter().any(|x| { x.at == fmt + 8 && x.bytes == 31_999u32.to_le_bytes() }));
        assert!(format.fields.iter().any(|x| { x.at == fmt + 12 && x.bytes == 3u16.to_le_bytes() }));

        r.forbid("ByteRateOverflow");
        r.forbid("AlignmentOverflow");
    }
}

#[test]
fn layout_byte_rate_overflow_precedes_alignment_disagreement() {
    // Ordinary RIFF isolates the arithmetic proof from extended counts.
    // Two channels of eight-bit PCM require a stride of two.
    // 2,147,483,648 multiplied by two is exactly 2^32.
    let mut fmt = basic(1, 2, 0x8000_0000, 8);
    u32_at(&mut fmt, 8, 1);
    u16_at(&mut fmt, 12, 3);

    let image = simple(23, fmt, &[], None);
    let payload = image.base + 20;

    let expected = [("ByteRateOverflow", payload + 8), ("AlignmentMismatch", payload + 12)];

    let r = exercise_complete_order(&image, &expected);

    assert_eq!(product(0x8000_0000, 2, u64::from(ESC)), Some(Product::FieldOverflow(4_294_967_296)));
    assert_number_pair(&r, "AlignmentMismatch", 3, 2);
    r.forbid("AlignmentOverflow");
    r.forbid("ByteRateMismatch");
}

#[test]
fn layout_alignment_product_crosses_unsigned_sixteen_bit_boundary() {
    // 32,768 channels of sixteen-bit PCM require 65,536 bytes per frame.
    // The mathematical byte rate at one Hz is representable independently.
    let mut fmt = basic(1, 32_768, 1, 16);
    u32_at(&mut fmt, 8, 65_536);
    u16_at(&mut fmt, 12, 1);

    let image = simple(23, fmt, &[], None);
    let payload = image.base + 20;

    let expected = [("AlignmentOverflow", payload + 12)];

    let r = exercise_complete_order(&image, &expected);

    assert_eq!(product(32_768, 2, u64::from(u16::MAX)), Some(Product::FieldOverflow(65_536)));

    r.forbid("ByteRateOverflow");
    r.forbid("ByteRateMismatch");
    r.forbid("AlignmentMismatch");
}

fn bw64_extensible_float(byte_rate: u32, alignment: u16, valid: u16) -> Image {
    let mut image = Image::new(17, Family::Bw64);

    // Three frames of single-channel 32-bit IEEE float.
    // Reserved bytes deliberately contain a nonzero count-like value.
    let ds = ds_payload(0, 12, 19, &[]);
    image.push(*b"ds64", &ds, 0);

    let mut format = extensible(1, 8_000, 32, valid, 0, FLOAT);
    u32_at(&mut format, 8, byte_rate);
    u16_at(&mut format, 12, alignment);
    image.push(*b"fmt ", &format, 0);

    image.push(*b"fact", &fact(3), 0);
    let data_index = image.push(*b"data", &samples(12), 0);
    image.escape(data_index, Origin::Dedicated(image.base + DATA64_AT));

    let resolved = image.bytes.len() as u64 - 8;
    u32_at(&mut image.bytes, OUTER_AT as usize, ESC);
    u64_at(&mut image.bytes, FORM64_AT as usize, resolved);

    assert_eq!(image.chunks[1].payload.start, image.base + FORMAT_AT);
    assert_eq!(image.chunks[1].payload.end, image.base + FORMAT_AT + 40);
    assert_eq!(&image.bytes[(FORMAT_AT + 24) as usize..(FORMAT_AT + 40) as usize], &FLOAT);

    image
}

#[test]
fn bw64_float_subtype_is_the_offending_representation_field() {
    let image = bw64_extensible_float(32_000, 4, 32);
    let fmt = image.base + FORMAT_AT;

    let expected = [("Bw64Representation", fmt + 24)];

    let r = exercise_complete_order(&image, &expected);

    assert_eq!(r.evidence.extended.count, None);
    assert_eq!(r.evidence.extended.reserved, Some(image.base + COUNT_AT..image.base + COUNT_AT + 8));

    let format = r.record(*b"fmt ", 0);
    assert!(format.fields.iter().any(|x| { x.at == fmt + 24 && x.bytes == FLOAT }));

    r.forbid("UnsupportedSubtype");
    r.forbid("UnsupportedTag");
    r.forbid("InvalidPrecision");
    r.forbid("AlignmentMismatch");
    r.forbid("ByteRateMismatch");
    r.forbid("ExtendedFrames");
    r.forbid("CountConflict");
}

#[test]
fn bw64_float_mismatches_precede_subtype_finding_by_offset() {
    let image = bw64_extensible_float(31_999, 3, 32);
    let fmt = image.base + FORMAT_AT;

    // Exact IEEE float subtype establishes a known fixed representation.
    // The BW64 representation restriction is independent of the incorrect
    // byte-rate and alignment declarations.
    let expected = [("ByteRateMismatch", fmt + 8), ("AlignmentMismatch", fmt + 12), ("Bw64Representation", fmt + 24)];

    let r = exercise_complete_order(&image, &expected);

    assert_number_pair(&r, "ByteRateMismatch", 31_999, 32_000);
    assert_number_pair(&r, "AlignmentMismatch", 3, 4);

    let format = r.record(*b"fmt ", 0);
    assert!(format.fields.iter().any(|x| { x.at == fmt + 24 && x.bytes == FLOAT }));

    r.forbid("UnsupportedSubtype");
    r.forbid("UnsupportedTag");
    r.forbid("InvalidPrecision");
    r.forbid("ExtendedFrames");
}

#[test]
fn bw64_float_precision_and_layout_order_is_field_relative() {
    let image = bw64_extensible_float(31_999, 3, 24);
    let fmt = image.base + FORMAT_AT;

    // The width is 32, with a contradictory precision of 24.
    // All four offending fields have distinct absolute positions.
    let expected = [("ByteRateMismatch", fmt + 8), ("AlignmentMismatch", fmt + 12), ("InvalidPrecision", fmt + 18), ("Bw64Representation", fmt + 24)];

    let r = exercise_complete_order(&image, &expected);

    assert_number_pair(&r, "ByteRateMismatch", 31_999, 32_000);
    assert_number_pair(&r, "AlignmentMismatch", 3, 4);
    assert_number_pair(&r, "InvalidPrecision", 24, 32);

    assert_eq!(r.evidence.extended.count, None);

    let format = r.record(*b"fmt ", 0);
    assert!(format.fields.iter().any(|x| { x.at == fmt + 18 && x.bytes == 24u16.to_le_bytes() }));
    assert!(format.fields.iter().any(|x| { x.at == fmt + 24 && x.bytes == FLOAT }));

    r.forbid("UnsupportedSubtype");
    r.forbid("ExtendedFrames");
    r.forbid("CountConflict");
}
