// Independent qualification of numeric size provenance and proof order.
//
// Expected finding sequences are fixed by the authored wire coordinates.
// The subject supplies observations only.
//
// An escaped data length uses the dedicated data declaration.
// An escaped metadata length uses its assigned table size declaration.
// An inline marker remains a separate field from either numeric source.

use super::q_adapter::*;
use super::q_binding::*;
use super::q_fixtures::*;
use super::q_model::*;

const FORM64: u64 = 20;
const DATA64: u64 = 28;
const COUNT64: u64 = 36;
const DS_INLINE: u64 = 16;
const TABLE_FIRST_ID: u64 = 48;
const TABLE_FIRST_SIZE: u64 = 52;

type Expected = (&'static str, u64);

fn sequence(r: &Snapshot) -> Vec<Expected> {
    r.findings.iter().map(|f| (f.reason, f.at)).collect()
}

fn assert_observations(r: &Snapshot, expected: &[Expected], established: usize, capacity: usize) {
    assert!(established <= expected.len());
    assert_eq!(r.input_error, None);

    let retained = established.min(capacity);

    assert_eq!(sequence(r), expected[..retained]);
    assert_eq!(r.findings.len(), retained);
    assert_eq!(r.total, established as u64);
    assert_eq!(r.omitted, (established - retained) as u64);
    assert_eq!(r.total, r.omitted.checked_add(r.findings.len() as u64).unwrap());
    assert_eq!(r.usage.get(Dimension::Findings), established as u64);
    assert!(r.usage.get(Dimension::Work) >= established as u64);

    if established != 0 || r.status != Status::Complete {
        assert!(!r.clean);
    }
}

fn assert_refusal(r: &Snapshot, expected: &[Expected], ceiling: usize, capacity: usize) {
    assert!(ceiling < expected.len());
    assert_observations(r, expected, ceiling, capacity);

    let Status::Refused(x) = &r.status else {
        panic!("expected findings refusal at {ceiling}, observed {:?}", r.status);
    };

    assert_eq!(x.dimension, Dimension::Findings);
    assert_eq!(x.used, ceiling as u64);
    assert_eq!(x.additional, 1);
    assert_eq!(x.ceiling, ceiling as u64);
    assert!(!x.storage);
    assert_ne!(r.evidence.scope, "Finished");
    assert!(!r.clean);
}

fn same_result(reference: &Snapshot, actual: &Snapshot, retained: usize) {
    assert_eq!(actual.evidence, reference.evidence);
    assert_eq!(actual.status, reference.status);
    assert_eq!(actual.total, reference.total);
    assert_eq!(actual.clean, reference.clean);
    assert_eq!(actual.findings, reference.findings[..retained]);
}

fn exercise_prefixes(plan: &Plan<'_>, expected: &[Expected]) -> Snapshot {
    assert!(!expected.is_empty());

    let full = inspect(plan);
    assert_observations(&full, expected, expected.len(), plan.findings);
    assert_eq!(full.omitted, 0);
    assert!(!full.clean);

    for capacity in 0..=expected.len() + 2 {
        let mut p = plan.clone();
        p.findings = capacity;

        let r = inspect(&p);
        assert_observations(&r, expected, expected.len(), capacity);
        same_result(&full, &r, capacity.min(expected.len()));

        // Destination capacity must not change any completed work.
        assert_eq!(r.usage, full.usage);
        assert_eq!(r.needs, full.needs);
        assert_eq!(r.submitted, full.submitted);
        assert_eq!(r.confirmed, full.confirmed);
    }

    for ceiling in 0..=expected.len() {
        let mut stop_reference = None;

        for capacity in [0, 1, expected.len(), expected.len() + 1] {
            let mut p = plan.clone();
            p.findings = capacity;
            p.limits.set(Dimension::Findings, ceiling as u64);

            let r = inspect(&p);

            if ceiling == expected.len() {
                assert_observations(&r, expected, expected.len(), capacity);
                same_result(&full, &r, capacity.min(expected.len()));
                assert_eq!(r.usage, full.usage);
            } else {
                assert_refusal(&r, expected, ceiling, capacity);
                assert_eq!(r.findings, full.findings[..capacity.min(ceiling)]);

                let observation = (r.status.clone(), r.evidence.clone(), r.usage, r.needs.clone(), r.submitted.clone(), r.confirmed.clone());
                if let Some(first) = &stop_reference {
                    assert_eq!(&observation, first);
                } else {
                    stop_reference = Some(observation);
                }
            }
        }
    }

    full
}

fn exercise_schedules(plan: &Plan<'_>, expected: &[Expected], full: &Snapshot) {
    let base = plan.source.base();
    let end = plan.source.end();

    for cut in base..=end {
        let mut p = plan.clone();
        p.windows = Some(cuts(base, end, cut));

        let r = inspect(&p);
        assert_observations(&r, expected, expected.len(), p.findings);
        same_result(full, &r, expected.len());
    }

    for step in [1, 2, 3, 5, 7, 11, 17] {
        for capacity in [0, 1, expected.len().saturating_sub(1), expected.len()] {
            let mut p = plan.clone();
            p.windows = Some(schedule(base, end, step));
            p.findings = capacity;

            let r = inspect(&p);
            assert_observations(&r, expected, expected.len(), capacity);
            same_result(full, &r, capacity.min(expected.len()));

            assert_eq!(r.usage.get(Dimension::Windows), r.submitted.len() as u64);
        }
    }

    for step in [1, 3, 7] {
        for ceiling in 0..expected.len() {
            let mut stop_reference = None;

            for capacity in [0, 1, expected.len()] {
                let mut p = plan.clone();
                p.windows = Some(schedule(base, end, step));
                p.findings = capacity;
                p.limits.set(Dimension::Findings, ceiling as u64);

                let r = inspect(&p);
                assert_refusal(&r, expected, ceiling, capacity);
                assert_eq!(r.findings, full.findings[..capacity.min(ceiling)]);

                let observation = (r.status.clone(), r.evidence.clone(), r.usage, r.submitted.clone());
                if let Some(first) = &stop_reference {
                    assert_eq!(&observation, first);
                } else {
                    stop_reference = Some(observation);
                }
            }
        }
    }
}

fn exercise(plan: &Plan<'_>, expected: &[Expected]) -> Snapshot {
    let full = exercise_prefixes(plan, expected);
    exercise_schedules(plan, expected, &full);
    full
}

fn assert_no_audio(r: &Snapshot, audio: &core::ops::Range<u64>) {
    for n in &r.needs {
        if let InputNeed::Bytes(request) = n {
            assert!(!intersects(request, audio));
        }
    }
    for submitted in &r.submitted {
        assert!(!intersects(submitted, audio));
    }
}

fn assert_numbers(r: &Snapshot, why: &str, observed: u64, required: u64) {
    let finding = r.finding(why);
    assert_eq!(finding.observed, ObservedValue::Number(observed));
    assert_eq!(finding.required, ObservedValue::Number(required));
}

fn escape_form(image: &mut Image) {
    let resolved = image.bytes.len() as u64 - 8;
    u32_at(&mut image.bytes, 4, ESC);
    u64_at(&mut image.bytes, FORM64 as usize, resolved);
}

fn escaped_pcm(family: Family, physical_bytes: usize, dedicated_bytes: u64, count_space: u64) -> Image {
    let mut image = Image::new(17, family);

    image.push(*b"ds64", &ds_payload(0, dedicated_bytes, count_space, &[]), 0);
    image.push(*b"fmt ", &basic(1, 2, 8_000, 16), 0);

    let data = image.push(*b"data", &samples(physical_bytes), 0xd7);
    image.escape(data, Origin::Dedicated(image.base + DATA64));
    escape_form(&mut image);

    assert_eq!(image.chunks[0].header.start, image.base + 12);
    assert_eq!(image.chunks[1].payload.start, image.base + 56);
    assert_eq!(image.chunks[2].header.start, image.base + 72);
    assert_eq!(image.audio().start, image.base + 80);
    assert_eq!(&image.bytes[76..80], &ESC.to_le_bytes());
    assert_eq!(&image.bytes[28..36], &dedicated_bytes.to_le_bytes());

    image
}

#[test]
fn escaped_incomplete_frame_uses_dedicated_numeric_field() {
    for family in [Family::Rf64, Family::Bw64] {
        for bytes in [9usize, 10, 11] {
            let image = escaped_pcm(family, bytes, bytes as u64, 2);
            let b = image.base;
            let audio = image.audio();

            // Stride four gives two complete frames and respectively
            // one, two or three residual bytes.
            //
            // The marker at relative offset 76 is canonical. The
            // numeric length comes from the dedicated field at 28.
            let expected = [("IncompleteFrame", b + DATA64)];

            let r = exercise(&Plan::guarded(&image), &expected);
            assert_eq!(r.status, Status::Complete);

            assert_eq!(r.evidence.extended.data, Some((b + DATA64, bytes as u64)));
            assert_eq!(r.evidence.audio, Some(audio.clone()));
            assert_eq!(r.evidence.proved_audio, Some(audio.clone()));

            let expected_frames = Frames { whole: 2, remainder: bytes as u64 - 8 };
            assert_eq!(r.evidence.declared_frames, Some(expected_frames.clone()));
            assert_eq!(r.evidence.proved_frames, Some(expected_frames.clone()));

            let data = r.record(*b"data", 0);
            assert_eq!(data.inline, Some((b + 76, ESC)));
            assert_eq!(data.size, Some((bytes as u64, Origin::Dedicated(b + DATA64))));
            assert_eq!(data.declared_frames, Some(expected_frames.clone()));
            assert_eq!(data.proved_frames, Some(expected_frames));

            let pad = (bytes & 1 != 0).then_some(audio.end..audio.end + 1);
            assert_eq!(data.pad, pad);
            if bytes & 1 != 0 {
                assert!(data.pad_proved);
            }

            r.forbid("DataMarker");
            r.forbid("DataConflict");
            r.forbid("MissingPad");
            r.forbid("ExtendedFrames");
            r.forbid("FactFrames");

            assert_no_audio(&r, &audio);
        }
    }
}

#[test]
fn escaped_incomplete_frame_waits_for_data_declaration() {
    let image = escaped_pcm(Family::Rf64, 11, 11, 2);
    let b = image.base;

    // The dedicated number itself provides no proof of a selected
    // escaped data length before the child marker is complete.
    for available in 0..4 {
        let mut p = Plan::guarded(&image);
        p.windows = Some(std::iter::once(b..b + 76 + available).collect());

        let r = inspect(&p);
        assert_observations(&r, &[], 0, p.findings);
        assert_eq!(r.evidence.extended.data, Some((b + DATA64, 11)));
        assert!(matches!(r.status, Status::Need(InputNeed::Bytes(_))));
        assert!(!r.clean);
        r.forbid("MissingData");
        r.forbid("IncompleteFrame");
    }

    // Completion of the marker selects the previously observed number.
    // The finding points backward to that number.
    let expected = [("IncompleteFrame", b + DATA64)];
    let mut p = Plan::guarded(&image);
    p.windows = Some(std::iter::once(b..b + 80).collect());

    let r = inspect(&p);
    assert_observations(&r, &expected, 1, p.findings);
    assert_eq!(r.record(*b"data", 0).inline, Some((b + 76, ESC)));
    assert_eq!(r.record(*b"data", 0).size, Some((11, Origin::Dedicated(b + DATA64))));
}

#[test]
fn escaped_dedicated_data_overrun_uses_numeric_declaration() {
    for family in [Family::Rf64, Family::Bw64] {
        // Twelve physical payload bytes are inside the form.
        // The dedicated declaration requests sixteen.
        // Count four agrees with the declared integral size in RF64.
        let image = escaped_pcm(family, 12, 16, 4);
        let b = image.base;
        let audio = image.audio();

        assert_eq!(image.end(), b + 92);
        assert_eq!(audio, b + 80..b + 92);
        assert_eq!(b + 80 + 16, b + 96);

        let expected = [("ChildOverrun", b + DATA64)];

        let r = exercise(&Plan::guarded(&image), &expected);

        assert_eq!(r.evidence.form, Some(b..b + 92));
        assert_eq!(r.evidence.extended.data, Some((b + DATA64, 16)));

        let data = r.record(*b"data", 0);
        assert_eq!(data.inline, Some((b + 76, ESC)));
        assert_eq!(data.size, Some((16, Origin::Dedicated(b + DATA64))));

        r.forbid("DataMarker");
        r.forbid("DataConflict");
        r.forbid("FormPastEnd");
        r.forbid("Trailer");
        r.forbid("IncompleteFrame");
        r.forbid("ExtendedFrames");
        r.forbid("MissingData");

        assert_no_audio(&r, &audio);
    }
}

fn table_overrun_image(family: Family, target_first: bool) -> (Image, u32) {
    let preceding = *b"pr01";
    let target = *b"ov02";

    let entries = if target_first { [(target, 26u64), (preceding, 2u64)] } else { [(preceding, 2u64), (target, 26u64)] };

    // Physical child order remains fixed while table order changes.
    // The selected numeric declaration must follow table index.
    let image = extended(family, 3, &entries, &[(preceding, vec![0xa1, 0xb2]), (target, vec![0x31, 0x42, 0x53])], None);

    let target_index = if target_first { 0 } else { 1 };
    let b = image.base;

    // ds64 has 52 payload bytes, followed by a 24-byte format chunk.
    // The preceding escaped child occupies ten bytes.
    // The target begins at 106 and its payload begins at 114.
    // Twenty-four physical bytes remain inside the form.
    assert_eq!(image.chunks[0].payload, b + 20..b + 72);
    assert_eq!(image.chunks[1].header.start, b + 72);
    assert_eq!(image.chunks[2].header.start, b + 96);
    assert_eq!(image.chunks[3].header.start, b + 106);
    assert_eq!(image.chunks[3].payload.start, b + 114);
    assert_eq!(image.end(), b + 138);
    assert_eq!(image.end() - image.chunks[3].payload.start, 24);

    let source = TABLE_FIRST_SIZE + 12 * u64::from(target_index);
    let at = usize::try_from(source).unwrap();
    assert_eq!(&image.bytes[at..at + 8], &26u64.to_le_bytes());

    (image, target_index)
}

#[test]
fn escaped_table_overrun_tracks_selected_entry_size() {
    for family in [Family::Rf64, Family::Bw64] {
        for target_first in [false, true] {
            let (image, target_index) = table_overrun_image(family, target_first);
            let b = image.base;
            let offset = b + TABLE_FIRST_SIZE + 12 * u64::from(target_index);

            // The size is twenty-six and only twenty-four bytes remain.
            // Neither the table identifier nor the escaped child marker
            // supplies this numeric value.
            let expected = [("ChildOverrun", offset)];

            let r = exercise(&Plan::guarded(&image), &expected);
            assert_eq!(r.evidence.entries.len(), 2);

            let entry = &r.evidence.entries[target_index as usize];
            assert_eq!(entry.index, target_index);
            assert_eq!(entry.id, (b + TABLE_FIRST_ID + 12 * u64::from(target_index), *b"ov02",));
            assert_eq!(entry.size, Some((offset, 26)));
            assert!(entry.assigned.is_some());

            let target = r.record(*b"ov02", 0);
            assert_eq!(target.inline, Some((b + 110, ESC)));
            assert_eq!(target.size, Some((26, Origin::Table { index: target_index, offset },)));

            let preceding_index = 1 - target_index;
            let preceding = r.record(*b"pr01", 0);
            assert_eq!(
                preceding.size,
                Some((2, Origin::Table { index: preceding_index, offset: b + TABLE_FIRST_SIZE + 12 * u64::from(preceding_index) },))
            );

            assert_eq!(r.evidence.audio, None);
            r.forbid("UnresolvedSize");
            r.forbid("AmbiguousSize");
            r.forbid("UnusedEntry");
            r.forbid("MissingData");
            r.forbid("FormPastEnd");
            r.forbid("Trailer");

            assert_no_audio(&r, &image.audio());
        }
    }
}

#[test]
fn assigned_table_overrun_waits_for_complete_escape_marker() {
    let (image, target_index) = table_overrun_image(Family::Rf64, false);
    let b = image.base;
    let offset = b + TABLE_FIRST_SIZE + 12 * u64::from(target_index);

    for available in 0..4 {
        let mut p = Plan::guarded(&image);
        p.windows = Some(std::iter::once(b..b + 110 + available).collect());

        let r = inspect(&p);
        assert_observations(&r, &[], 0, p.findings);

        assert_eq!(r.evidence.entries[target_index as usize].size, Some((offset, 26)));
        assert!(matches!(r.status, Status::Need(InputNeed::Bytes(_))));
        assert!(!r.clean);
        r.forbid("ChildOverrun");
        r.forbid("UnusedEntry");
        r.forbid("MissingData");
    }

    let mut p = Plan::guarded(&image);
    p.windows = Some(std::iter::once(b..b + 114).collect());

    let expected = [("ChildOverrun", offset)];

    let r = inspect(&p);
    assert_observations(&r, &expected, 1, p.findings);
    assert_eq!(r.record(*b"ov02", 0).size, Some((26, Origin::Table { index: target_index, offset },)));
}

fn short_extended(family: Family, declared: u64) -> Image {
    let mut image = extended(family, 3, &[], &[], None);
    u64_at(&mut image.bytes, FORM64 as usize, declared);

    assert_eq!(image.chunks[0].header.start, image.base + 12);
    assert_eq!(image.chunks[0].payload.start, image.base + 20);
    assert_eq!(image.chunks[0].payload.end, image.base + 48);
    assert_eq!(&image.bytes[16..20], &28u32.to_le_bytes());

    image
}

fn short_form_order(base: u64, declared: u64) -> Vec<Expected> {
    let trailer = base + 8 + declared;
    let child = base + DS_INLINE;
    let dedicated = base + FORM64;

    // The leading ds64 child ends at base + 48.
    // Every case here resolves the form to an earlier endpoint.
    assert!(declared < 40);

    if declared < 4 {
        // Trailer is at relative offset 8 through 11.
        // Both child overrun and undersized form are also proved.
        return vec![("Trailer", trailer), ("ChildOverrun", child), ("SmallForm", dedicated)];
    }

    if declared <= 8 {
        // At declared size eight, the trailer begins exactly at the
        // offending ds64 inline length field. Trailer precedes child
        // overrun in the specified condition order.
        return vec![("Trailer", trailer), ("ChildOverrun", child)];
    }

    // With a later trailer start, the child's offending length field
    // precedes the trailer location.
    vec![("ChildOverrun", child), ("Trailer", trailer)]
}

#[test]
fn known_end_short_extended_form_orders_trailer_and_child_conditions() {
    for family in [Family::Rf64, Family::Bw64] {
        for declared in [0u64, 1, 2, 3, 4, 7, 8, 9, 12, 19, 20, 39] {
            let image = short_extended(family, declared);
            let b = image.base;
            let end = b + 8 + declared;
            let expected = short_form_order(b, declared);
            let p = Plan::dense(&image);

            let r = exercise(&p, &expected);

            assert_eq!(r.evidence.extended.form, Some((b + FORM64, declared)));
            assert_eq!(r.evidence.inline, Some((b + 4, ESC)));
            assert_eq!(r.evidence.trailer, Some(end..image.end()));
            assert_eq!(r.record(*b"ds64", 0).inline, Some((b + DS_INLINE, 28)));

            assert_eq!(r.finding("Trailer").at, end);
            assert_eq!(r.finding("ChildOverrun").at, b + DS_INLINE);

            if declared < 4 {
                assert_numbers(&r, "SmallForm", declared, 4);
            } else {
                r.forbid("SmallForm");
            }

            r.forbid("FormPastEnd");
            r.forbid("MissingFormat");
            r.forbid("MissingData");
            r.forbid("UnusedEntry");
            r.forbid("OuterMarker");
            assert!(!r.clean);
        }
    }
}

#[test]
fn known_end_trailer_tie_has_exact_retention_and_ceiling() {
    let image = short_extended(Family::Rf64, 8);
    let b = image.base;
    let shared = b + DS_INLINE;

    assert_eq!(b + 8 + 8, shared);

    let expected = [("Trailer", shared), ("ChildOverrun", shared)];

    let plan = Plan::dense(&image);
    let full = exercise(&plan, &expected);

    // With one retained finding and an unrestricted findings ceiling,
    // both conditions are established and the latter is omitted.
    let mut one = plan.clone();
    one.findings = 1;
    let retained = inspect(&one);

    assert_observations(&retained, &expected, 2, 1);
    assert_eq!(retained.findings[0], full.findings[0]);
    assert_eq!(retained.omitted, 1);
    assert_eq!(retained.evidence, full.evidence);

    // With a findings ceiling of one, the second condition is refused.
    // It has not been established and contributes no omitted finding.
    one.limits.set(Dimension::Findings, 1);
    let stopped = inspect(&one);

    assert_refusal(&stopped, &expected, 1, 1);
    assert_eq!(stopped.omitted, 0);
    assert_eq!(stopped.findings[0], full.findings[0]);

    one.findings = 0;
    let empty = inspect(&one);
    assert_refusal(&empty, &expected, 1, 0);
    assert_eq!(empty.omitted, 1);
    assert_eq!(empty.status, stopped.status);
    assert_eq!(empty.evidence, stopped.evidence);
    assert_eq!(empty.usage, stopped.usage);
}

#[test]
fn known_end_does_not_prove_trailer_before_dedicated_size_completes() {
    for family in [Family::Rf64, Family::Bw64] {
        for declared in [2u64, 8, 9, 39] {
            let image = short_extended(family, declared);
            let b = image.base;

            for available in 0..8 {
                let end = b + FORM64 + available;
                let mut p = Plan::dense(&image);
                p.windows = Some(std::iter::once(b..end).collect());

                let r = inspect(&p);
                assert_observations(&r, &[], 0, p.findings);
                assert_eq!(r.evidence.extended.form, None);
                assert_eq!(r.evidence.trailer, None);
                assert!(!r.clean);

                r.forbid("Trailer");
                r.forbid("ChildOverrun");
                r.forbid("SmallForm");
            }

            // Supply exactly through the eighth dedicated size byte.
            // The complete set of simultaneous findings is now known.
            let mut p = Plan::dense(&image);
            p.windows = Some(std::iter::once(b..b + FORM64 + 8).collect());

            let expected = short_form_order(b, declared);
            let r = inspect(&p);
            assert_observations(&r, &expected, expected.len(), p.findings);
            assert_eq!(r.evidence.extended.form, Some((b + FORM64, declared)));
            assert_eq!(r.evidence.trailer, Some(b + 8 + declared..image.end()));
        }
    }
}

#[test]
fn confirmed_end_changes_trailer_proof_without_changing_child_source() {
    let image = short_extended(Family::Rf64, 3);
    let b = image.base;
    let proof_end = b + FORM64 + 8;

    let mut unknown = Plan::dense(&image);
    unknown.end = None;
    unknown.windows = Some(std::iter::once(b..proof_end).collect());

    let unknown_expected = [("ChildOverrun", b + DS_INLINE), ("SmallForm", b + FORM64)];

    let a = exercise_prefixes(&unknown, &unknown_expected);
    assert_eq!(a.evidence.trailer, None);
    a.forbid("Trailer");

    let mut known = unknown.clone();
    known.end = Some(image.end());

    let known_expected = [("Trailer", b + 11), ("ChildOverrun", b + DS_INLINE), ("SmallForm", b + FORM64)];

    let z = exercise_prefixes(&known, &known_expected);
    assert_eq!(z.evidence.trailer, Some(b + 11..image.end()));
    assert_eq!(z.evidence.extended.form, a.evidence.extended.form);
    assert_eq!(z.findings[1..], a.findings);
}

fn late_format_image(family: Family, count_space: u64, raw_fact: Option<u32>, byte_rate: u32) -> Image {
    let mut image = Image::new(17, family);

    image.push(*b"ds64", &ds_payload(0, 12, count_space, &[]), 0);

    if let Some(n) = raw_fact {
        image.push(*b"fact", &fact(n), 0);
    }

    // Data precedes the sole format declaration. Its selected numeric
    // size is known before the fixed-width layout can establish frames.
    let data = image.push(*b"data", &samples(12), 0);
    image.escape(data, Origin::Dedicated(image.base + DATA64));

    let mut format = basic(1, 2, 8_000, 16);
    u32_at(&mut format, 8, byte_rate);
    image.push(*b"fmt ", &format, 0);

    escape_form(&mut image);

    let b = image.base;
    let fact_bytes = if raw_fact.is_some() { 12 } else { 0 };
    let data_header = b + 48 + fact_bytes;
    let format_payload = b + 76 + fact_bytes;

    assert_eq!(image.audio(), data_header + 8..data_header + 20);
    assert_eq!(image.chunks.last().unwrap().payload.start, format_payload);
    assert_eq!(image.end(), format_payload + 16);

    image
}

fn assert_late_layout(r: &Snapshot, image: &Image, expected_rate: u32) {
    let format = image.chunks.last().unwrap().payload.start;

    assert_eq!(r.status, Status::Complete);
    assert_eq!(r.evidence.audio, Some(image.audio()));
    assert_eq!(r.evidence.proved_audio, Some(image.audio()));

    let counts = Frames { whole: 3, remainder: 0 };

    assert_eq!(r.evidence.declared_frames, Some(counts.clone()));
    assert_eq!(r.evidence.proved_frames, Some(counts.clone()));

    let data = r.record(*b"data", 0);
    assert_eq!(data.size, Some((12, Origin::Dedicated(image.base + DATA64))));
    assert_eq!(data.declared_frames, Some(counts.clone()));
    assert_eq!(data.proved_frames, Some(counts));

    let fmt = r.record(*b"fmt ", 0);
    assert!(fmt.fields.iter().any(|field| { field.at == format + 8 && field.bytes == expected_rate.to_le_bytes() }));
    assert!(fmt.fields.iter().any(|field| { field.at == format + 12 && field.bytes == 4u16.to_le_bytes() }));

    r.forbid("MissingFormat");
    r.forbid("MissingData");
    r.forbid("AlignmentMismatch");
    r.forbid("IncompleteFrame");
    r.forbid("DataMarker");
    r.forbid("DataConflict");

    assert_no_audio(r, &image.audio());
}

fn assert_before_late_format(image: &Image, earlier: &[Expected]) {
    let b = image.base;
    let format_header = image.chunks.last().unwrap().header.start;

    let mut p = Plan::guarded(image);
    p.windows = Some(std::iter::once(b..format_header).collect());

    let r = inspect(&p);
    assert_observations(&r, earlier, earlier.len(), p.findings);

    assert_eq!(r.evidence.audio, Some(image.audio()));
    assert_eq!(r.evidence.proved_audio, Some(image.audio()));
    assert_eq!(r.evidence.declared_frames, None);
    assert_eq!(r.evidence.proved_frames, None);

    assert!(matches!(r.status, Status::Need(InputNeed::Bytes(_))));
    r.forbid("ExtendedFrames");
    r.forbid("FactFrames");
    r.forbid("ByteRateMismatch");
    r.forbid("MissingFormat");

    assert_no_audio(&r, &image.audio());
}

#[test]
fn late_rf64_format_proves_extended_count_before_byte_rate_issue() {
    let image = late_format_image(Family::Rf64, 7, None, 31_999);
    let b = image.base;

    // Data header begins at relative offset 48.
    // The format payload begins at 76 and byte rate is at 84.
    //
    // Reversal is established earlier. The later format establishes
    // both a verified stride and an inconsistent byte rate.
    // The count field precedes the byte-rate field within that event.
    let expected = [("Reversed", b + 48), ("ExtendedFrames", b + COUNT64), ("ByteRateMismatch", b + 84)];

    assert_before_late_format(&image, &expected[..1]);
    let r = exercise(&Plan::guarded(&image), &expected);

    assert_late_layout(&r, &image, 31_999);
    assert_numbers(&r, "ExtendedFrames", 7, 3);
    assert_numbers(&r, "ByteRateMismatch", 31_999, 32_000);

    assert_eq!(r.evidence.extended.count, Some((b + COUNT64, 7)));
    r.forbid("CountConflict");
    r.forbid("FactFrames");
}

#[test]
fn late_rf64_format_orders_both_counts_before_byte_rate_issue() {
    let image = late_format_image(Family::Rf64, 7, Some(7), 31_999);
    let b = image.base;

    // The fact payload is at 56, data header at 60, format payload
    // at 88 and its byte-rate field at 96.
    // Equal count declarations yield no earlier count disagreement.
    let expected = [("Reversed", b + 60), ("ExtendedFrames", b + COUNT64), ("FactFrames", b + 56), ("ByteRateMismatch", b + 96)];

    assert_before_late_format(&image, &expected[..1]);
    let r = exercise(&Plan::guarded(&image), &expected);

    assert_late_layout(&r, &image, 31_999);
    assert_numbers(&r, "ExtendedFrames", 7, 3);
    assert_numbers(&r, "FactFrames", 7, 3);
    assert_numbers(&r, "ByteRateMismatch", 31_999, 32_000);

    assert_eq!(r.record(*b"fact", 0).fact, Some((b + 56, 7)));
    assert_eq!(r.record(*b"fact", 0).fact_resolved, Some(7));
    r.forbid("CountConflict");
}

#[test]
fn late_bw64_format_orders_literal_fact_without_reserved_count() {
    let image = late_format_image(Family::Bw64, 7, Some(7), 31_999);
    let b = image.base;

    let expected = [("Reversed", b + 60), ("FactFrames", b + 56), ("ByteRateMismatch", b + 96)];

    assert_before_late_format(&image, &expected[..1]);
    let r = exercise(&Plan::guarded(&image), &expected);

    assert_late_layout(&r, &image, 31_999);
    assert_numbers(&r, "FactFrames", 7, 3);
    assert_numbers(&r, "ByteRateMismatch", 31_999, 32_000);

    assert_eq!(r.evidence.extended.count, None);
    assert_eq!(r.evidence.extended.reserved, Some(b + COUNT64..b + COUNT64 + 8));

    r.forbid("ExtendedFrames");
    r.forbid("CountConflict");
}

#[test]
fn earlier_count_conflict_and_reversal_survive_late_layout_ordering() {
    let image = late_format_image(Family::Rf64, 7, Some(5), 31_999);
    let b = image.base;

    // Three distinct proof events occur in physical order.
    //
    // First the literal fact contradicts the extended count.
    // Next the premature data child establishes reversal.
    // Finally the late layout proves both count-to-frame disagreements
    // and the byte-rate disagreement.
    let expected =
        [("CountConflict", b + COUNT64), ("Reversed", b + 60), ("ExtendedFrames", b + COUNT64), ("FactFrames", b + 56), ("ByteRateMismatch", b + 96)];

    let mut fact_only = Plan::guarded(&image);
    fact_only.windows = Some(std::iter::once(b..b + 60).collect());

    let first = inspect(&fact_only);
    assert_observations(&first, &expected[..1], 1, fact_only.findings);
    assert_eq!(first.evidence.audio, None);
    assert_numbers(&first, "CountConflict", 7, 5);

    assert_before_late_format(&image, &expected[..2]);

    let r = exercise(&Plan::guarded(&image), &expected);
    assert_late_layout(&r, &image, 31_999);

    assert_eq!(r.findings[0], first.findings[0]);
    assert_numbers(&r, "CountConflict", 7, 5);
    assert_numbers(&r, "ExtendedFrames", 7, 3);
    assert_numbers(&r, "FactFrames", 5, 3);
    assert_numbers(&r, "ByteRateMismatch", 31_999, 32_000);
}

#[test]
fn late_format_ceiling_stops_inside_simultaneous_numeric_proofs() {
    let image = late_format_image(Family::Rf64, 7, Some(7), 31_999);
    let b = image.base;

    let expected = [("Reversed", b + 60), ("ExtendedFrames", b + COUNT64), ("FactFrames", b + 56), ("ByteRateMismatch", b + 96)];

    // One earlier reversal is already established. Granting one more
    // finding admits the earlier extended count field and refuses fact.
    // Granting two more admits fact and refuses the byte-rate issue.
    for ceiling in [2usize, 3] {
        let mut stop_reference = None;

        for capacity in [0, 1, 2, 3, 4, 5] {
            let mut p = Plan::guarded(&image);
            p.findings = capacity;
            p.limits.set(Dimension::Findings, ceiling as u64);

            let r = inspect(&p);
            assert_refusal(&r, &expected, ceiling, capacity);

            assert_eq!(r.evidence.extended.count, Some((b + COUNT64, 7)));
            assert_eq!(r.record(*b"fact", 0).fact, Some((b + 56, 7)));
            assert_eq!(r.record(*b"data", 0).size, Some((12, Origin::Dedicated(b + DATA64))));

            let format = r.record(*b"fmt ", 0);
            assert!(format.fields.iter().any(|field| { field.at == b + 96 && field.bytes == 31_999u32.to_le_bytes() }));

            let observation = (r.status.clone(), r.evidence.clone(), r.usage, r.needs.clone(), r.submitted.clone());

            if let Some(first) = &stop_reference {
                assert_eq!(&observation, first);
            } else {
                stop_reference = Some(observation);
            }
        }
    }
}
