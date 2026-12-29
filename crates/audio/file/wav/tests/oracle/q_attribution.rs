// Independent diagnostic attribution tests.
//
// A finding caused by a numeric length identifies the original field
// supplying that length. The finding's identifier and occurrence belong
// to the affected physical child, including when the number was stored
// in a different top-level chunk.
//
// All expected coordinates are derived from authored wire dimensions.
// No subject finding supplies an expected identifier, occurrence or
// field location.

use super::q_adapter::*;
use super::q_binding::*;
use super::q_fixtures::*;
use super::q_model::*;

const BASE: u64 = 29;
const FORM64: u64 = 20;
const DATA64: u64 = 28;
const FIRST_TABLE_ID: u64 = 48;
const FIRST_TABLE_SIZE: u64 = 52;

const FORMAT: Id = *b"fmt ";
const FACT: Id = *b"fact";
const DATA: Id = *b"data";
const META: Id = *b"qA91";
const OTHER: Id = *b"qB72";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExpectedAttribution {
    reason: &'static str,
    at: u64,
    id: Id,
    occurrence: u64,
}

fn check_finding(report: &Snapshot, expected: ExpectedAttribution) {
    let matching = report.findings.iter().filter(|finding| finding.reason == expected.reason).collect::<Vec<_>>();

    // Each authored fixture contains exactly one instance of the
    // targeted condition. A second instance is independently erroneous.
    assert_eq!(matching.len(), 1, "expected one {:?}, observed {:?}", expected, report.findings);

    let finding = matching[0];

    assert_eq!(finding.reason, expected.reason);
    assert_eq!(finding.at, expected.at);
    assert_eq!(finding.id, Some(expected.id));
    assert_eq!(finding.occurrence, Some(expected.occurrence));
}

fn check_accounting(report: &Snapshot) {
    assert_eq!(report.input_error, None);
    assert_eq!(report.total, report.omitted.checked_add(report.findings.len() as u64).unwrap());
    assert_eq!(report.usage.get(Dimension::Findings), report.total);
    assert!(report.usage.get(Dimension::Work) >= report.total);
    assert!(!report.clean);
}

fn check_no_audio(report: &Snapshot, image: &Image) {
    let audio = image.audio();

    for need in &report.needs {
        if let InputNeed::Bytes(r) = need {
            assert!(!intersects(r, &audio));
        }
    }

    for r in &report.submitted {
        assert!(!intersects(r, &audio));
    }
}

fn exercise_attribution(image: &Image, expected: ExpectedAttribution) -> Snapshot {
    let plan = Plan::guarded(image);
    let full = inspect(&plan);

    check_accounting(&full);
    check_no_audio(&full, image);
    assert_eq!(full.omitted, 0);
    check_finding(&full, expected);

    // The reference observation supplies only the position of the
    // target within any additional independently reported conditions.
    // Its four required attribution properties are fixed above.
    let target_index = full.findings.iter().position(|finding| finding.reason == expected.reason).unwrap();

    for capacity in 0..=full.findings.len() + 1 {
        let mut p = plan.clone();
        p.findings = capacity;
        let r = inspect(&p);

        check_accounting(&r);
        check_no_audio(&r, image);

        let retained = capacity.min(full.findings.len());
        assert_eq!(r.findings, full.findings[..retained]);
        assert_eq!(r.total, full.total);
        assert_eq!(r.omitted, full.total - retained as u64);
        assert_eq!(r.status, full.status);
        assert_eq!(r.evidence, full.evidence);
        assert_eq!(r.usage, full.usage);
        assert_eq!(r.needs, full.needs);
        assert_eq!(r.submitted, full.submitted);

        if capacity > target_index {
            check_finding(&r, expected);
        } else {
            r.forbid(expected.reason);
        }
    }

    // Every wire cut includes all interiors of the selected u64 size,
    // the child identifier and the escaped inline marker.
    for cut in image.base..=image.end() {
        let mut p = plan.clone();
        p.windows = Some(cuts(image.base, image.end(), cut));

        let r = inspect(&p);
        check_accounting(&r);
        check_no_audio(&r, image);
        check_finding(&r, expected);

        assert_eq!(r.findings, full.findings);
        assert_eq!(r.omitted, 0);
        assert_eq!(r.total, full.total);
        assert_eq!(r.status, full.status);
        assert_eq!(r.evidence, full.evidence);
    }

    for step in [1, 2, 3, 5, 7, 11] {
        for capacity in [0, target_index, target_index + 1, full.findings.len()] {
            let mut p = plan.clone();
            p.windows = Some(schedule(image.base, image.end(), step));
            p.findings = capacity;

            let r = inspect(&p);
            check_accounting(&r);
            check_no_audio(&r, image);

            let retained = capacity.min(full.findings.len());
            assert_eq!(r.findings, full.findings[..retained]);
            assert_eq!(r.total, full.total);
            assert_eq!(r.omitted, full.total - retained as u64);
            assert_eq!(r.status, full.status);
            assert_eq!(r.evidence, full.evidence);

            if capacity > target_index {
                check_finding(&r, expected);
            } else {
                r.forbid(expected.reason);
            }
        }
    }

    full
}

fn finish_extended(image: &mut Image) {
    let resolved = image.bytes.len() as u64 - 8;
    u32_at(&mut image.bytes, 4, ESC);
    u64_at(&mut image.bytes, FORM64 as usize, resolved);
}

fn table_size_offset(index: u32) -> u64 {
    BASE + FIRST_TABLE_SIZE + 12 * u64::from(index)
}

fn table_id_offset(index: u32) -> u64 {
    BASE + FIRST_TABLE_ID + 12 * u64::from(index)
}

fn table_origin(index: u32) -> Origin {
    Origin::Table { index, offset: table_size_offset(index) }
}

fn check_table_source(report: &Snapshot, id: Id, occurrence: u64, index: u32, inline_at: u64, numeric_length: u64) {
    let numeric_at = table_size_offset(index);
    let identifier_at = table_id_offset(index);

    assert_ne!(numeric_at, inline_at);
    assert_ne!(numeric_at, identifier_at);

    let entry = &report.evidence.entries[index as usize];
    assert_eq!(entry.index, index);
    assert_eq!(entry.id, (identifier_at, id));
    assert_eq!(entry.size, Some((numeric_at, numeric_length)));
    assert!(entry.assigned.is_some());

    let descriptor = report.record(id, occurrence);
    assert_eq!(descriptor.id, id);
    assert_eq!(descriptor.occurrence, occurrence);
    assert_eq!(descriptor.inline, Some((inline_at, ESC)));
    assert_eq!(descriptor.size, Some((numeric_length, table_origin(index))));
}

fn check_dedicated_source(report: &Snapshot, inline_at: u64, numeric_length: u64) {
    let numeric_at = BASE + DATA64;
    assert_ne!(numeric_at, inline_at);

    assert_eq!(report.evidence.extended.data, Some((numeric_at, numeric_length)));

    let descriptor = report.record(DATA, 0);
    assert_eq!(descriptor.id, DATA);
    assert_eq!(descriptor.occurrence, 0);
    assert_eq!(descriptor.inline, Some((inline_at, ESC)));
    assert_eq!(descriptor.size, Some((numeric_length, Origin::Dedicated(numeric_at))));
}

fn append_escaped_data(image: &mut Image, bytes: usize) {
    let index = image.push(DATA, &samples(bytes), 0xc5);
    image.escape(index, Origin::Dedicated(BASE + DATA64));
}

// A two-entry table gives the target its own size field at relative
// offset 64, independently of its physical occurrence number.
//
// Relative layout with two table entries
//
// form header                 [0,12)
// ds64 header                 [12,20)
// ds64 fixed payload          [20,48)
// table entry zero            [48,60)
// table entry one             [60,72)
// preceding metadata header   [72,80)
// preceding payload           [80,82)
// target format header        [82,90)
// target format inline size   [86,90)
// target format payload       [90,...)

fn escaped_format_image(family: Family, payload: &[u8]) -> Image {
    let mut image = Image::new(BASE, family);
    let entries = [(OTHER, 2u64), (FORMAT, payload.len() as u64)];

    image.push(*b"ds64", &ds_payload(0, 12, 3, &entries), 0);

    let preceding = image.push(OTHER, &[0x38, 0x91], 0);
    image.escape(preceding, table_origin(0));

    let target = image.push(FORMAT, payload, 0x6d);
    image.escape(target, table_origin(1));

    append_escaped_data(&mut image, 12);
    finish_extended(&mut image);

    assert_eq!(image.chunks[0].payload, BASE + 20..BASE + 72);
    assert_eq!(image.chunks[1].header, BASE + 72..BASE + 80);
    assert_eq!(image.chunks[2].header, BASE + 82..BASE + 90);
    assert_eq!(image.chunks[2].payload.start, BASE + 90);
    assert_eq!(image.chunks[2].occurrence, 0);
    assert_eq!(&image.bytes[60..64], &FORMAT);
    assert_eq!(&image.bytes[64..72], &(payload.len() as u64).to_le_bytes());
    assert_eq!(&image.bytes[86..90], &ESC.to_le_bytes());

    image
}

fn check_escaped_format(family: Family, payload: &[u8], reason: &'static str) -> Snapshot {
    let image = escaped_format_image(family, payload);

    let expected = ExpectedAttribution { reason, at: BASE + 64, id: FORMAT, occurrence: 0 };

    let report = exercise_attribution(&image, expected);

    assert_eq!(report.status, Status::Complete);
    assert_eq!(report.evidence.entries.len(), 2);

    check_table_source(&report, OTHER, 0, 0, BASE + 76, 2);
    check_table_source(&report, FORMAT, 0, 1, BASE + 86, payload.len() as u64);

    assert_ne!(expected.at, BASE + 86);
    assert_ne!(expected.at, BASE + 60);
    assert_ne!(expected.at, BASE + 90);
    assert_ne!(expected.at, BASE + DATA64);

    let format = report.record(FORMAT, 0);
    assert_eq!(format.payload, Some(BASE + 90..BASE + 90 + payload.len() as u64));

    report.forbid("UnresolvedSize");
    report.forbid("AmbiguousSize");
    report.forbid("UnusedEntry");
    report.forbid("MissingFormat");
    report.forbid("MissingData");
    report.forbid("DataMarker");

    report
}

#[test]
fn table_resolved_short_format_identifies_format_occurrence_and_size() {
    for family in [Family::Rf64, Family::Bw64] {
        let original = basic(1, 2, 8_000, 16);

        for length in [0usize, 1, 7, 14, 15] {
            let report = check_escaped_format(family, &original[..length], "ShortFormat");

            // Table entry one belongs to format occurrence zero.
            // Neither the ds64 occurrence nor the table index supplies
            // the diagnostic occurrence.
            let finding = report.finding("ShortFormat");
            assert_eq!(finding.id, Some(*b"fmt "));
            assert_eq!(finding.occurrence, Some(0));
            assert_eq!(finding.at, BASE + 64);
            assert_ne!(finding.at, BASE + 86);

            report.forbid("PartialExtension");
        }
    }
}

#[test]
fn table_resolved_partial_extension_identifies_format_and_size() {
    for family in [Family::Rf64, Family::Bw64] {
        let mut payload = basic(1, 2, 8_000, 16);

        // A single extension-length byte gives exactly seventeen
        // payload bytes. Its required pad lies outside that length.
        payload.push(0x16);
        assert_eq!(payload.len(), 17);

        let report = check_escaped_format(family, &payload, "PartialExtension");

        let format = report.record(FORMAT, 0);
        assert_eq!(format.payload, Some(BASE + 90..BASE + 107));
        assert_eq!(format.pad, Some(BASE + 107..BASE + 108));
        assert!(format.pad_proved);

        let finding = report.finding("PartialExtension");
        assert_eq!(finding.id, Some(FORMAT));
        assert_eq!(finding.occurrence, Some(0));
        assert_eq!(finding.at, BASE + 64);
        assert_ne!(finding.at, BASE + 86);
        assert_ne!(finding.at, BASE + 106);

        report.forbid("ShortFormat");
        report.forbid("MissingPad");
    }
}

#[test]
fn table_resolved_short_extensible_identifies_format_and_size() {
    for family in [Family::Rf64, Family::Bw64] {
        let original = extensible(2, 8_000, 16, 16, 0, PCM);

        for length in [18usize, 24, 38, 39] {
            let payload = &original[..length];

            let report = check_escaped_format(family, payload, "ShortExtensible");

            let finding = report.finding("ShortExtensible");
            assert_eq!(finding.id, Some(FORMAT));
            assert_eq!(finding.occurrence, Some(0));
            assert_eq!(finding.at, BASE + 64);

            // The extension declaration remains 22. Its separate
            // overrun condition cannot replace the short total-size
            // condition or change the latter's numeric provenance.
            report.require("ExtensionOverrun");
            report.forbid("ShortFormat");
            report.forbid("PartialExtension");

            let format = report.record(FORMAT, 0);
            assert!(format.fields.iter().any(|field| { field.at == BASE + 90 && field.bytes == 65534u16.to_le_bytes() }));
            assert!(format.fields.iter().any(|field| { field.at == BASE + 106 && field.bytes == 22u16.to_le_bytes() }));

            assert_ne!(finding.at, BASE + 86);
            assert_ne!(finding.at, BASE + 90);
            assert_ne!(finding.at, BASE + 106);
        }
    }
}

// The same fact identifier can occur first as an ordinary inline
// declaration and later as an escaped declaration. Only the escaped
// occurrence consumes the table entry.
//
// Relative layout with one table entry
//
// ds64 ends                   60
// format header               [60,68)
// format payload              [68,84)
// optional first fact         [84,96)
// escaped fact size           88 or 100
// selected table size         52

fn escaped_fact_image(family: Family, payload: &[u8], repeated: bool) -> Image {
    let mut image = Image::new(BASE, family);
    let entries = [(FACT, payload.len() as u64)];

    image.push(*b"ds64", &ds_payload(0, 12, 3, &entries), 0);
    image.push(FORMAT, &basic(1, 2, 8_000, 16), 0);

    if repeated {
        image.push(FACT, &fact(3), 0);
    }

    let target = image.push(FACT, payload, 0x74);
    image.escape(target, table_origin(0));

    append_escaped_data(&mut image, 12);
    finish_extended(&mut image);

    let inline_at = if repeated { 100usize } else { 88usize };
    let occurrence = u64::from(repeated);

    assert_eq!(image.chunks[0].payload.end, BASE + 60);
    assert_eq!(image.chunks[1].payload, BASE + 68..BASE + 84);
    assert_eq!(image.chunks[target].header.start + 4, BASE + inline_at as u64);
    assert_eq!(image.chunks[target].occurrence, occurrence);
    assert_eq!(&image.bytes[48..52], &FACT);
    assert_eq!(&image.bytes[52..60], &(payload.len() as u64).to_le_bytes());
    assert_eq!(&image.bytes[inline_at..inline_at + 4], &ESC.to_le_bytes());

    image
}

#[test]
fn table_resolved_short_fact_identifies_physical_occurrence() {
    for family in [Family::Rf64, Family::Bw64] {
        for repeated in [false, true] {
            for length in 0usize..4 {
                let contents = [0x91, 0x34, 0xba];
                let image = escaped_fact_image(family, &contents[..length], repeated);

                let occurrence = u64::from(repeated);
                let inline_at = BASE + if repeated { 100 } else { 88 };

                let expected = ExpectedAttribution { reason: "ShortFact", at: BASE + FIRST_TABLE_SIZE, id: FACT, occurrence };

                let report = exercise_attribution(&image, expected);

                assert_eq!(report.status, Status::Complete);
                assert_eq!(report.evidence.entries.len(), 1);

                check_table_source(&report, FACT, occurrence, 0, inline_at, length as u64);

                let descriptor = report.record(FACT, occurrence);
                assert_eq!(descriptor.fact, None);
                assert_eq!(descriptor.fact_resolved, None);

                let finding = report.finding("ShortFact");
                assert_eq!(finding.id, Some(FACT));
                assert_eq!(finding.occurrence, Some(occurrence));
                assert_eq!(finding.at, BASE + FIRST_TABLE_SIZE);
                assert_ne!(finding.at, inline_at);

                if repeated {
                    let first = report.record(FACT, 0);
                    assert_eq!(first.inline, Some((BASE + 88, 4)));
                    assert_eq!(first.size, Some((4, Origin::Inline(BASE + 88))));
                    assert_eq!(first.fact, Some((BASE + 92, 3)));
                    assert_eq!(first.fact_resolved, Some(3));

                    let duplicate = report.finding("RepeatedFact");
                    assert_eq!(duplicate.id, Some(FACT));
                    assert_eq!(duplicate.occurrence, Some(1));

                    // The table index is zero and the affected fact
                    // occurrence is one.
                    assert_eq!(finding.occurrence, Some(1));
                } else {
                    report.forbid("RepeatedFact");
                }

                report.forbid("UnresolvedSize");
                report.forbid("AmbiguousSize");
                report.forbid("UnusedEntry");
                report.forbid("MissingData");
            }
        }
    }
}

fn dedicated_image(family: Family, physical: usize, declared: u64, count_space: u64) -> Image {
    let mut image = Image::new(BASE, family);

    image.push(*b"ds64", &ds_payload(0, declared, count_space, &[]), 0);
    image.push(FORMAT, &basic(1, 2, 8_000, 16), 0);
    append_escaped_data(&mut image, physical);
    finish_extended(&mut image);

    assert_eq!(image.chunks[0].payload, BASE + 20..BASE + 48);
    assert_eq!(image.chunks[1].payload, BASE + 56..BASE + 72);
    assert_eq!(image.chunks[2].header, BASE + 72..BASE + 80);
    assert_eq!(image.audio().start, BASE + 80);

    assert_eq!(&image.bytes[28..36], &declared.to_le_bytes());
    assert_eq!(&image.bytes[76..80], &ESC.to_le_bytes());

    image
}

#[test]
fn dedicated_incomplete_frame_identifies_data_occurrence() {
    for family in [Family::Rf64, Family::Bw64] {
        for length in [9usize, 10, 11] {
            let image = dedicated_image(family, length, length as u64, 2);

            let expected = ExpectedAttribution { reason: "IncompleteFrame", at: BASE + DATA64, id: DATA, occurrence: 0 };

            let report = exercise_attribution(&image, expected);

            assert_eq!(report.status, Status::Complete);
            assert_eq!(report.total, 1);

            check_dedicated_source(&report, BASE + 76, length as u64);

            let finding = report.finding("IncompleteFrame");
            assert_eq!(finding.id, Some(DATA));
            assert_eq!(finding.occurrence, Some(0));
            assert_eq!(finding.at, BASE + DATA64);
            assert_ne!(finding.at, BASE + 76);

            let counts = Frames { whole: 2, remainder: length as u64 - 8 };

            assert_eq!(report.evidence.declared_frames, Some(counts.clone()));
            assert_eq!(report.evidence.proved_frames, Some(counts.clone()));

            let data = report.record(DATA, 0);
            assert_eq!(data.declared_frames, Some(counts.clone()));
            assert_eq!(data.proved_frames, Some(counts));

            report.forbid("DataMarker");
            report.forbid("DataConflict");
            report.forbid("ExtendedFrames");
            report.forbid("MissingPad");
        }
    }
}

#[test]
fn dedicated_child_overrun_identifies_data_occurrence() {
    for family in [Family::Rf64, Family::Bw64] {
        // The form has twelve physical data bytes. The selected
        // dedicated declaration requires sixteen. Count four agrees
        // with the declared integral frame count.
        let image = dedicated_image(family, 12, 16, 4);

        assert_eq!(image.end(), BASE + 92);
        assert_eq!(image.audio(), BASE + 80..BASE + 92);

        let expected = ExpectedAttribution { reason: "ChildOverrun", at: BASE + DATA64, id: DATA, occurrence: 0 };

        let report = exercise_attribution(&image, expected);

        assert_eq!(report.total, 1);
        assert_eq!(report.evidence.form, Some(BASE..BASE + 92));
        check_dedicated_source(&report, BASE + 76, 16);

        let finding = report.finding("ChildOverrun");
        assert_eq!(finding.reason, "ChildOverrun");
        assert_eq!(finding.at, BASE + 28);
        assert_eq!(finding.id, Some(*b"data"));
        assert_eq!(finding.occurrence, Some(0));

        // The offending number resides in ds64. The affected child
        // remains the first data occurrence.
        assert_ne!(finding.id, Some(*b"ds64"));
        assert_ne!(finding.at, BASE + 76);

        report.forbid("DataMarker");
        report.forbid("DataConflict");
        report.forbid("FormPastEnd");
        report.forbid("Trailer");
        report.forbid("IncompleteFrame");
    }
}

// Table index and physical occurrence are independently variable.
//
// A first ordinary child with the target identifier is optional.
// A differently named escaped metadata child consumes the other entry.
// The final escaped target declares 26 bytes with 24 remaining.
//
// The first ordinary same-ID occurrence consumes no table entry.

fn table_overrun_image(family: Family, repeated: bool, target_index: u32) -> Image {
    assert!(target_index <= 1);

    let mut image = Image::new(BASE, family);

    let entries = if target_index == 0 { [(META, 26u64), (OTHER, 2u64)] } else { [(OTHER, 2u64), (META, 26u64)] };

    image.push(*b"ds64", &ds_payload(0, 12, 3, &entries), 0);
    image.push(FORMAT, &basic(1, 2, 8_000, 16), 0);

    if repeated {
        image.push(META, &[0x65, 0x42, 0x31, 0x20], 0);
    }

    let preceding = image.push(OTHER, &[0x78, 0x43], 0);
    image.escape(preceding, table_origin(1 - target_index));

    let target = image.push(META, &[0x35, 0xe8, 0x99], 0x57);
    image.escape(target, table_origin(target_index));

    append_escaped_data(&mut image, 12);
    finish_extended(&mut image);

    let extra = if repeated { 12u64 } else { 0 };
    let marker = BASE + 110 + extra;
    let payload = BASE + 114 + extra;

    assert_eq!(image.chunks[0].payload.end, BASE + 72);
    assert_eq!(image.chunks[1].payload.end, BASE + 96);
    assert_eq!(image.chunks[target].header.start + 4, marker);
    assert_eq!(image.chunks[target].payload.start, payload);
    assert_eq!(image.chunks[target].occurrence, u64::from(repeated));
    assert_eq!(image.end(), BASE + 138 + extra);
    assert_eq!(image.end() - payload, 24);

    let relative_size = usize::try_from(table_size_offset(target_index) - BASE).unwrap();

    assert_eq!(&image.bytes[relative_size..relative_size + 8], &26u64.to_le_bytes());

    let relative_marker = usize::try_from(marker - BASE).unwrap();
    assert_eq!(&image.bytes[relative_marker..relative_marker + 4], &ESC.to_le_bytes());

    image
}

#[test]
fn table_child_overrun_uses_physical_occurrence_and_selected_size() {
    for family in [Family::Rf64, Family::Bw64] {
        for repeated in [false, true] {
            for target_index in [0u32, 1] {
                let image = table_overrun_image(family, repeated, target_index);

                let occurrence = u64::from(repeated);
                let extra = if repeated { 12u64 } else { 0 };
                let numeric_at = table_size_offset(target_index);
                let inline_at = BASE + 110 + extra;

                let expected = ExpectedAttribution { reason: "ChildOverrun", at: numeric_at, id: META, occurrence };

                let report = exercise_attribution(&image, expected);

                assert_eq!(report.total, 1);
                assert_eq!(report.evidence.entries.len(), 2);

                check_table_source(&report, META, occurrence, target_index, inline_at, 26);

                check_table_source(&report, OTHER, 0, 1 - target_index, BASE + 100 + extra, 2);

                let finding = report.finding("ChildOverrun");

                assert_eq!(finding.reason, "ChildOverrun");
                assert_eq!(finding.at, numeric_at);
                assert_eq!(finding.id, Some(META));
                assert_eq!(finding.occurrence, Some(occurrence));

                assert_ne!(finding.at, inline_at);
                assert_ne!(finding.at, table_id_offset(target_index));
                assert_ne!(finding.at, table_size_offset(1 - target_index));
                assert_ne!(finding.id, Some(*b"ds64"));
                assert_ne!(finding.id, Some(OTHER));

                if repeated {
                    let first = report.record(META, 0);
                    assert_eq!(first.inline, Some((BASE + 100, 4)));
                    assert_eq!(first.size, Some((4, Origin::Inline(BASE + 100))));
                    assert_eq!(first.payload, Some(BASE + 104..BASE + 108));

                    // This distinguishes a second physical occurrence
                    // from entry zero when the table order is reversed.
                    assert_eq!(finding.occurrence, Some(1));
                }

                assert_eq!(report.evidence.audio, None);
                report.forbid("UnresolvedSize");
                report.forbid("AmbiguousSize");
                report.forbid("UnusedEntry");
                report.forbid("MissingData");
                report.forbid("FormPastEnd");
                report.forbid("Trailer");
            }
        }
    }
}

#[test]
fn reversed_table_order_changes_only_target_numeric_location() {
    for family in [Family::Rf64, Family::Bw64] {
        for repeated in [false, true] {
            let first = table_overrun_image(family, repeated, 0);
            let second = table_overrun_image(family, repeated, 1);

            // Only the table permutation changes. Every child header
            // and physical payload retains its original location.
            assert_eq!(&first.bytes[..48], &second.bytes[..48]);
            assert_eq!(&first.bytes[72..], &second.bytes[72..]);

            let a = inspect(&Plan::guarded(&first));
            let b = inspect(&Plan::guarded(&second));

            let occurrence = u64::from(repeated);

            check_finding(&a, ExpectedAttribution { reason: "ChildOverrun", at: BASE + 52, id: META, occurrence });
            check_finding(&b, ExpectedAttribution { reason: "ChildOverrun", at: BASE + 64, id: META, occurrence });

            let left = a.finding("ChildOverrun");
            let right = b.finding("ChildOverrun");

            assert_eq!(left.reason, right.reason);
            assert_eq!(left.id, right.id);
            assert_eq!(left.occurrence, right.occurrence);
            assert_eq!(left.observed, right.observed);
            assert_eq!(left.required, right.required);
            assert_eq!(right.at - left.at, 12);

            assert_eq!(a.record(META, occurrence).header, b.record(META, occurrence).header);
            assert_eq!(a.record(META, occurrence).inline, b.record(META, occurrence).inline);
        }
    }
}
