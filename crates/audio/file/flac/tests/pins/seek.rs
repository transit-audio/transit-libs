//! Bounded random access and verification over synthetic immutable sources.
use super::*;
use transit_audio_file_flac::{
    Budget, Cost, Counter, Cursor, DigestStatus, Evidence, Index, Landing, Point, Source, Span, Step, Table, Workspace, count, load_table, verify,
};

const REV: u64 = 115;
const CAP: Budget = Budget { requests: 2048, bytes: 1 << 20, work: 1 << 25, candidates: 1024 };

struct Data {
    src: Source,
    bytes: Vec<u8>,
    words: Vec<i32>,
    table: Vec<u8>,
}

fn table(payload: &[u8]) -> Table<'_> {
    Table { span: Span { offset: 46, len: payload.len() as u32 }, payload }
}

fn entry(sample: u64, relative: u64, block: u16) -> Vec<u8> {
    let mut row = sample.to_be_bytes().to_vec();
    row.extend(relative.to_be_bytes());
    row.extend(block.to_be_bytes());
    row
}

fn data(full: usize, known: bool) -> Data {
    let mut bytes = info(16, 16, 1, 16, 48000, if known { 16 * full as u64 + 5 } else { 0 });
    let mut table = Vec::new();
    let mut words = Vec::new();
    for i in 0..=full {
        let count = if i == full { 5 } else { 16 };
        let start = i * 16;
        let values: Vec<i64> = (start..start + count).map(|j| ((j * 103 + 829) % 65536) as i64 - 32768).collect();
        words.extend(values.iter().map(|&v| v as i32));
        table.extend(entry(start as u64, (bytes.len() - 42) as u64, count as u16));
        let mut b = Bits::default();
        b.raw(16, &values);
        let mut h = vec![255, 248, 96, 0];
        assert!(i < 2048);
        if i < 128 {
            h.push(i as u8);
        } else {
            h.extend([192 | (i >> 6) as u8, 128 | (i as u8 & 63)]);
        }
        h.push(count as u8 - 1);
        bytes.extend(seal(h, &b));
    }
    for _ in 0..2 {
        table.extend(entry(u64::MAX, 0, 0));
    }
    bytes[4] = 0;
    let frames = bytes.split_off(42);
    bytes.push(0x83);
    bytes.extend(&(table.len() as u32).to_be_bytes()[1..]);
    bytes.extend(&table);
    let audio = bytes.len() as u64;
    bytes.extend(frames);
    let src =
        Source { info: prefix42(&bytes).unwrap(), audio, extent: bytes.len() as u64, revision: REV, limits: Limits { frame_bytes: 64, ..LIMIT } };
    Data { src, bytes, words, table }
}

#[derive(Default)]
struct Memory {
    samples: [i32; 32],
    math: [i64; 32],
    pack: [u8; 4],
}
impl Memory {
    fn workspace(&mut self) -> Workspace<'_> {
        Workspace { scratch: &mut self.math, decoded: &mut self.samples, packed: &mut self.pack }
    }
}

fn limits(actual: Cost, cap: Budget) {
    assert!(actual.requests <= cap.requests);
    assert!(actual.bytes <= cap.bytes);
    assert!(actual.work <= cap.work);
    assert!(actual.rejected <= cap.candidates);
    assert!(actual.noncontiguous <= actual.requests);
}

// Exercise surplus responses as well as exact spans. Every request is
// checked at issuance, before the operation can consume the response.
macro_rules! drive {
    ($op:ident,$file:ident,$cap:expr) => {{
        let mut requests = 0u64;
        let mut total = 0u64;
        let mut largest = 0usize;
        let mut input = None;
        loop {
            let step = $op.step(REV, input);
            let cost = $op.cost();
            limits(cost, $cap);
            if let Ok(Step::Read { offset, len }) = &step {
                assert!(*len > 0);
                assert!(*offset >= $file.src.audio);
                let start = usize::try_from(*offset).unwrap();
                let end = start.checked_add(*len).unwrap();
                assert!(end <= $file.bytes.len());
                requests += 1;
                total += *len as u64;
                largest = largest.max(*len);
                input = Some(&$file.bytes[start..if requests % 2 == 1 { end } else { $file.bytes.len() }]);
            }
            assert_eq!((cost.requests, cost.bytes, cost.largest), (requests, total, largest));
            match step {
                Ok(Step::Read { .. }) => continue,
                Ok(Step::Done(value)) => break Ok((value, cost)),
                Err(e) => break Err(e),
            }
        }
    }};
}

fn read(
    file: &Data,
    cursor: &mut Cursor<'_>,
    target: Option<u64>,
    index: Option<Index<'_>>,
    out: &mut [i32],
    cap: Budget,
) -> Result<(Landing, Cost), Fault> {
    let mut mem = Memory::default();
    let mut stage = vec![0; out.len()];
    let mut planes = [&mut *out];
    let mut op = cursor.read(target, index, &mut planes, &mut stage, mem.workspace(), cap)?;
    drive!(op, file, cap)
}

fn count_all(file: &Data, cap: Budget) -> Result<(u64, Cost), Fault> {
    let mut mem = Memory::default();
    let mut workspace = mem.workspace();
    workspace.packed = &mut [];
    let mut op = count(file.src, workspace, cap)?;
    drive!(op, file, cap)
}

#[test]
fn duration_without_digest_or_table() {
    for known in [false, true] {
        let file = data(14, known);
        let (n, cost) = count_all(&file, CAP).unwrap();
        assert_eq!(n, file.words.len() as u64);
        assert!(cost.work > 0);
        let mut mem = Memory::default();
        let mut op = verify(file.src, None, &mut [], 1, mem.workspace(), CAP).unwrap();
        let (report, _) = drive!(op, file, CAP).unwrap();
        assert_eq!(report.digest, DigestStatus::Absent);
        assert_eq!((report.frames, report.samples), (15, n));
        assert!(report.index.points().is_empty());
    }
    let mut file = data(4, false);
    file.bytes[file.src.audio as usize + 42 + 10] ^= 16;
    bad(count_all(&file, CAP), "F.FrameCRC");
}

#[test]
fn failed_digest_retains_complete_frame_counts() {
    let mut file = data(9, false);
    file.bytes[26..42].fill(175);
    file.src.info = prefix42(&file.bytes).unwrap();
    assert_eq!(count_all(&file, CAP).unwrap().0, 149);
    let mut mem = Memory::default();
    let mut op = verify(file.src, None, &mut [], 1, mem.workspace(), CAP).unwrap();
    let fault = match drive!(op, file, CAP) {
        Err(e) => e,
        Ok(_) => panic!("accepted mismatched digest"),
    };
    assert_eq!((fault.rule, fault.byte), ("D.Mismatch", 26));
    assert_eq!((op.frames(), op.samples()), (10, 149));
}

#[test]
fn table_load_thinning_and_invalid_discarded_rows() {
    for known in [false, true] {
        let file = data(8, known);
        let mut points = [Point::default(); 10];
        let mut payload = file.table.clone();
        let last = payload.len() - 18;
        payload[last..].copy_from_slice(&entry(u64::MAX, u64::MAX, 0));
        let index = load_table(file.src, table(&payload), &mut points).unwrap();
        assert!(!index.anchored());
        assert_eq!(index.max_gap(), known.then_some(16));
        assert_eq!(index.points().len(), 9);
        for (i, p) in index.points().iter().enumerate() {
            assert_eq!((p.sample, p.offset, p.block), ((i * 16) as u64, file.src.audio + 42 * i as u64, if i == 8 { 5 } else { 16 }));
        }
        let index = load_table(file.src, table(&payload), &mut points[..1]).unwrap();
        assert_eq!(index.max_gap(), known.then_some(133));
        assert_eq!(index.points()[0].sample, 0);
        let index = load_table(file.src, table(&file.table[36..]), &mut points).unwrap();
        assert_eq!(index.max_gap(), known.then_some(32));
    }
    let file = data(8, true);
    let mut bad_rows = vec![file.table[..53].to_vec()];
    for row in [entry(16, 84, 16), entry(32, 42, 16), entry(32, file.src.extent, 16), entry(32, 84, 0), entry(32, 84, 17), entry(u64::MAX, 0, 0)] {
        let mut bytes = file.table.clone();
        bytes[36..54].copy_from_slice(&row);
        bad_rows.push(bytes);
    }
    bad_rows.push(entry(133, 0, 16));
    for (i, payload) in bad_rows.iter().enumerate() {
        let mut points = [Point { sample: 999, offset: 123, block: 30 }];
        let fault = bad_table(file.src, payload, &mut points);
        assert_eq!(fault.counter, None);
        if (1..=5).contains(&i) {
            assert_eq!((fault.byte, fault.declared), (82, Some(2)));
        }
        if i == 3 {
            assert_eq!(fault.rule, "T.Offset");
        }
        if i == 0 {
            assert_eq!((fault.rule, fault.byte), ("T.Length", 46));
        }
        if i == 1 {
            assert_eq!(fault.rule, "T.Order");
        }
        assert_eq!((points[0].sample, points[0].offset, points[0].block), (999, 123, 30));
    }
}
fn bad_table(src: Source, bytes: &[u8], points: &mut [Point]) -> Fault {
    match load_table(src, table(bytes), points) {
        Ok(_) => panic!("invalid table accepted"),
        Err(e) => e,
    }
}

#[test]
fn table_targets_checked_on_use_and_in_full_pass() {
    let file = data(8, true);
    for row in [entry(33, 84, 16), entry(32, 84, 15)] {
        let mut bytes = file.table.clone();
        bytes[36..54].copy_from_slice(&row);
        let fault = bad_table(file.src, &bytes, &mut [Point::default(); 9]);
        assert_eq!((fault.rule, fault.byte, fault.declared), ("T.Target", 82, Some(2)));
    }
    for (row, sparse) in [(entry(33, 84, 16), true), (entry(32, 85, 16), false)] {
        let mut bytes = file.table.clone();
        bytes[36..54].copy_from_slice(&row);
        let mut points = [Point::default(); 9];
        if sparse {
            // Omit the point at sample 48 so the shifted interval fits.
            bytes.drain(54..72);
            bytes.extend(entry(u64::MAX, 0, 0));
        }
        let i = load_table(file.src, table(&bytes), &mut points).unwrap();
        let mut suffix = [0; 16];
        let mut c = Cursor::new(file.src, &mut suffix).unwrap();
        let mut out = [GUARD; 3];
        let e = read(&file, &mut c, Some(35), Some(i), &mut out, CAP).err().unwrap();
        assert_eq!((e.rule, e.byte, e.declared, e.counter), ("T.Target", 82, Some(2), None));
        assert_eq!((out, c.position()), ([GUARD; 3], 0));
        read(&file, &mut c, Some(35), None, &mut out, CAP).unwrap();
        assert_eq!(out, file.words[35..38]);
        let mut mem = Memory::default();
        let mut op = verify(file.src, Some(table(&bytes)), &mut [], 1, mem.workspace(), CAP).unwrap();
        match drive!(op, file, CAP) {
            Err(e) => assert_eq!((e.rule, e.byte, e.declared), ("T.Target", 82, Some(2))),
            Ok(_) => panic!("invalid anchor verified"),
        }
    }
}

#[test]
fn prepared_index_shared_by_independent_cursors() {
    let file = data(64, true);
    let mut points = [Point::default(); 17];
    let mut mem = Memory::default();
    let mut op = verify(file.src, Some(table(&file.table)), &mut points, 4, mem.workspace(), CAP).unwrap();
    let (report, _) = drive!(op, file, CAP).unwrap();
    let index = report.index;
    assert!(index.anchored());
    assert_eq!(index.max_gap(), Some(64));
    assert_eq!(index.points().len(), 17);
    let mut sa = [0; 16];
    let mut sb = [0; 16];
    let mut a = Cursor::new(file.src, &mut sa).unwrap();
    let mut b = Cursor::new(file.src, &mut sb).unwrap();
    for (cursor, pos) in [(&mut a, 974), (&mut b, 513)] {
        let mut out = [GUARD; 23];
        let (landing, _) = read(&file, cursor, Some(pos), Some(index), &mut out, CAP).unwrap();
        assert_eq!(landing.evidence, Evidence::Anchored);
        assert_eq!((landing.first, landing.samples), (pos, 23));
        assert_eq!(out, file.words[pos as usize..pos as usize + 23]);
    }
    assert_eq!((a.position(), b.position()), (997, 536));
    let mut another = Cursor::new(Source { revision: REV + 1, ..file.src }, &mut sa).unwrap();
    let mut out = [GUARD; 2];
    let mut stage = [0; 2];
    let mut planes = [&mut out[..]];
    let mut other = Memory::default();
    let error = match another.read(Some(259), Some(index), &mut planes, &mut stage, other.workspace(), CAP) {
        Err(e) => e,
        Ok(mut operation) => operation.step(REV + 1, None).err().unwrap(),
    };
    assert_eq!(error.rule, "S.Changed");
    assert_eq!(another.position(), 0);
    assert_eq!(out, [GUARD; 2]);
}

#[test]
fn distant_bisection_and_indexed_short_tail() {
    for known in [true, false] {
        let file = data(1024, known);
        let mut suffix = [0; 16];
        let mut c = Cursor::new(file.src, &mut suffix).unwrap();
        let cap = Budget { requests: 96, bytes: 8192, ..CAP };
        let mut out = [GUARD; 13];
        let (landing, cost) = read(&file, &mut c, Some(15677), None, &mut out, cap).unwrap();
        assert_eq!(landing.first, 15677);
        assert_eq!(landing.evidence, Evidence::FrameChecked);
        assert!(cost.frames < 96);
        assert_eq!(out, file.words[15677..15690]);
        let mut points = vec![Point::default(); 1025];
        let index = load_table(file.src, table(&file.table), &mut points).unwrap();
        let (landing, _) = read(&file, &mut c, Some(16376), Some(index), &mut out, cap).unwrap();
        assert_eq!(landing.evidence, Evidence::FrameChecked);
        assert_eq!(out, file.words[16376..]);
        assert_eq!(c.position(), 16389);
        if known {
            read(&file, &mut c, Some(16389), None, &mut [], CAP).unwrap();
        }
        let old = out;
        assert!(read(&file, &mut c, Some(16380), None, &mut out, cap).is_err());
        assert_eq!(out, old);
        assert_eq!(c.position(), 16389);
    }
}

#[test]
fn cursor_suffix_survives_abandonment_io_and_revision_faults() {
    let file = data(10, true);
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut start = [GUARD; 3];
    read(&file, &mut c, None, None, &mut start, CAP).unwrap();
    assert_eq!(start, file.words[..3]);
    for mode in 0..4 {
        let mut out = [GUARD; 27];
        {
            let mut mem = Memory::default();
            let mut stage = [0; 27];
            let mut planes = [&mut out[..]];
            let mut op = c.read(None, None, &mut planes, &mut stage, mem.workspace(), CAP).unwrap();
            let Step::Read { offset, len } = op.step(REV, None).unwrap() else { panic!("missing read") };
            assert_eq!(op.cost().requests, 1);
            assert_eq!(op.cost().bytes, len as u64);
            let span = &file.bytes[offset as usize..offset as usize + len];
            if mode != 0 {
                let e = match mode {
                    1 => op.step(REV, None),
                    2 => op.step(REV, Some(&span[..len - 1])),
                    _ => op.step(REV + 1, Some(span)),
                }
                .err()
                .unwrap();
                assert_eq!(e.rule, if mode == 3 { "S.Changed" } else { "I.Read" });
            }
        }
        assert_eq!(out, [GUARD; 27]);
        assert_eq!(c.position(), 3);
    }
    let zero = Budget { requests: 0, bytes: 0, work: 0, candidates: 0 };
    let mut tail = [GUARD; 13];
    let (_, cost) = read(&file, &mut c, None, None, &mut tail, zero).unwrap();
    assert_eq!(cost.requests, 0);
    assert_eq!(tail, file.words[3..16]);
    let mut next = [GUARD; 24];
    read(&file, &mut c, None, None, &mut next, CAP).unwrap();
    assert_eq!(next, file.words[16..40]);
}

#[test]
fn budget_and_storage_refusals() {
    let file = data(9, true);
    assert!(Cursor::new(file.src, &mut [0; 15]).is_err());
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    for cap in [Budget { requests: 0, ..CAP }, Budget { bytes: 1, ..CAP }, Budget { work: 7, ..CAP }, Budget { requests: 1, bytes: 64, ..CAP }] {
        let mut out = [GUARD; 40];
        let e = read(&file, &mut c, None, None, &mut out, cap).err().unwrap();
        assert_eq!(e.rule, "B.Budget");
        assert_eq!((c.position(), out), (0, [GUARD; 40]));
        bad(count_all(&file, cap), "B.Budget");
    }
    let mut mem = Memory::default();
    let mut out = [GUARD; 6];
    let mut planes = [&mut out[..]];
    let mut stage = [0; 5];
    let err = match c.read(None, None, &mut planes, &mut stage, mem.workspace(), CAP) {
        Err(e) => e,
        Ok(mut op) => op.step(REV, None).err().unwrap(),
    };
    assert_eq!(err.rule, "B.Storage");
    assert_eq!(out, [GUARD; 6]);
    let bogus = Source { audio: u64::MAX, ..file.src };
    if let Ok(mut op) = count(bogus, mem.workspace(), CAP) {
        assert!(op.step(REV, None).is_err());
    }
}

#[test]
fn corrupted_successor_cannot_certify_a_distant_table_hit() {
    let mut file = data(60, true);
    // Corrupt the next header checksum but leave the chosen frame intact.
    file.bytes[file.src.audio as usize + 51 * 42 + 6] ^= 1;
    let mut points = [Point::default(); 61];
    let i = load_table(file.src, table(&file.table), &mut points).unwrap();
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD; 2];
    assert!(read(&file, &mut c, Some(801), Some(i), &mut out, CAP).is_err());
    assert_eq!((c.position(), out), (0, [GUARD; 2]));
}

#[test]
fn seek_classes_keep_the_callers_ceilings() {
    use transit_audio_file_flac::{Class, classify};
    let cap = Budget { requests: 19, bytes: 703, ..CAP };
    let absent = classify(None, 16, cap);
    assert!(matches!(absent.class, Class::Absent));
    assert_eq!((absent.requests, absent.bytes), (19, 703));
    for known in [true, false] {
        let file = data(4, known);
        let mut slots = [Point::default(); 5];
        let index = load_table(file.src, table(&file.table), &mut slots).unwrap();
        for threshold in [15, 16, u64::MAX] {
            let ceiling = classify(Some(index), threshold, cap);
            assert_eq!((ceiling.requests, ceiling.bytes), (19, 703));
            if known && threshold >= 16 {
                assert!(matches!(ceiling.class, Class::Dense));
            } else {
                assert!(matches!(ceiling.class, Class::Sparse));
            }
        }
    }
}

#[test]
fn count_work_boundary_and_terminal_steps() {
    let file = data(3, true);
    let (expected, cost) = count_all(&file, CAP).unwrap();
    for work in [cost.work, cost.work - 1] {
        let cap = Budget { work, ..CAP };
        let mut mem = Memory::default();
        let mut op = count(file.src, mem.workspace(), cap).unwrap();
        let result = drive!(op, file, cap);
        if work == cost.work {
            assert_eq!(result.unwrap().0, expected);
        } else {
            budget_fault(bad(result, "B.Budget"), Counter::Work);
        }
        assert_eq!(op.step(REV, None).err().unwrap().rule, "S.Closed");
    }
}

#[test]
fn insufficient_prepared_stride_storage() {
    let file = data(6, true);
    let mut slots = [Point::default(); 3];
    let mut mem = Memory::default();
    // Stride two requires frames 0, 2, 4 and 6.
    let fault = match verify(file.src, None, &mut slots, 2, mem.workspace(), CAP) {
        Err(e) => e,
        Ok(mut op) => drive!(op, file, CAP).err().unwrap(),
    };
    assert_eq!(fault.rule, "B.Storage");
}

#[test]
fn forward_read_uses_suffix_and_finishes_at_exact_end() {
    let file = data(3, true);
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut head = [GUARD; 13];
    read(&file, &mut c, None, None, &mut head, CAP).unwrap();
    assert_eq!(head, file.words[..13]);
    let mut crossing = [GUARD; 21];
    let (landing, cost) = read(&file, &mut c, None, None, &mut crossing, CAP).unwrap();
    assert_eq!(landing.first, 13);
    assert_eq!(crossing, file.words[13..34]);
    assert_eq!(cost.frames, 2);
    let mut tail = [GUARD; 19];
    read(&file, &mut c, None, None, &mut tail, CAP).unwrap();
    assert_eq!(tail, file.words[34..]);
    let (empty, _) = read(&file, &mut c, Some(53), None, &mut [], CAP).unwrap();
    assert_eq!((empty.first, empty.samples), (53, 0));
    assert!(read(&file, &mut c, Some(54), None, &mut [], CAP).is_err());
    let mut extra = [GUARD];
    assert!(read(&file, &mut c, None, None, &mut extra, CAP).is_err());
    assert_eq!((c.position(), extra), (53, [GUARD]));
}

fn budget_fault(e: Fault, counter: Counter) {
    assert_eq!((e.rule, e.counter), ("B.Budget", Some(counter)));
}

#[test]
fn physical_table_faults_and_invalid_spans() {
    let file = data(6, true);
    let len = file.table.len() as u32;
    let mut slots = [Point::default(); 1];
    for (offset, len) in [(45, len), (47, len), (46, len - 1), (46, len + 1), (u64::MAX, len)] {
        let t = Table { span: Span { offset, len }, payload: &file.table };
        let e = load_table(file.src, t, &mut slots).err().unwrap();
        assert_eq!((e.rule, e.counter), ("M.Extent", None));
        let mut mem = Memory::default();
        let e = match verify(file.src, Some(Table { span: Span { offset, len }, payload: &file.table }), &mut [], 1, mem.workspace(), CAP) {
            Err(e) => e,
            Ok(mut op) => drive!(op, file, CAP).err().unwrap(),
        };
        assert_eq!((e.rule, e.counter), ("M.Extent", None));
    }
    // A padding block moves the actual table payload away from the first possible offset.
    let mut shifted = data(6, true);
    shifted.bytes.splice(42..42, [1, 0, 0, 3, 0, 0, 0]);
    shifted.src.audio += 7;
    shifted.src.extent += 7;
    let start = 53;
    for (row, rule) in [(entry(48, 168, 16), "T.Order"), (entry(64, 168, 0), "T.Target"), (entry(64, shifted.src.extent, 16), "T.Offset")] {
        let pos = start + 4 * 18;
        shifted.bytes[pos..pos + 18].copy_from_slice(&row);
        let t = Table { span: Span { offset: start as u64, len }, payload: &shifted.bytes[start..shifted.src.audio as usize] };
        let e = load_table(shifted.src, t, &mut slots).err().unwrap();
        assert_eq!((e.rule, e.byte, e.declared, e.counter), (rule, pos as u64, Some(4), None));
    }
}

#[test]
fn independent_limit_counters() {
    let file = data(128, true);
    for (limits, counter) in
        [(Limits { metadata_bytes: 0, ..LIMIT }, Counter::MetadataBytes), (Limits { metadata_blocks: 0, ..LIMIT }, Counter::MetadataBlocks)]
    {
        let e = bad(Inspection::new(file.src.extent, limits).step(&file.bytes[..42]), "B.Budget");
        budget_fault(e, counter);
    }
    for (limits, counter) in [
        (Limits { frame_bytes: 0, ..LIMIT }, Counter::FrameBytes),
        (Limits { work: 0, ..LIMIT }, Counter::FrameWork),
        (Limits { work: 47, ..LIMIT }, Counter::FrameWork),
    ] {
        let mut d = Decoder::new(file.src.info, file.src.audio, file.src.extent, limits);
        budget_fault(refuse(&mut d, &file.bytes[file.src.audio as usize..], "B.Budget"), counter);
    }
    for (cap, counter) in [
        (Budget { requests: 0, ..CAP }, Counter::Requests),
        (Budget { bytes: 0, ..CAP }, Counter::Bytes),
        (Budget { work: 0, ..CAP }, Counter::Work),
        (Budget { work: 47, ..CAP }, Counter::Work),
        (Budget { requests: 1, ..CAP }, Counter::Requests),
    ] {
        budget_fault(count_all(&file, cap).unwrap_err(), counter);
    }
    let mut suffix = [0; 16];
    let mut cursor = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD; 2];
    let cap = Budget { candidates: 0, ..CAP };
    let e = read(&file, &mut cursor, Some(1801), None, &mut out, cap).err().unwrap();
    budget_fault(e, Counter::Candidates);
    assert_eq!((cursor.position(), out), (0, [GUARD; 2]));
    let mut mem = Memory::default();
    let cap = Budget { work: file.table.len() as u64 * 8 - 1, ..CAP };
    let e = match verify(file.src, Some(table(&file.table)), &mut [], 1, mem.workspace(), cap) {
        Err(e) => e,
        Ok(mut op) => drive!(op, file, cap).err().unwrap(),
    };
    budget_fault(e, Counter::Work);
}

#[test]
fn long_rice_frame_charges_replayed_reads() {
    let mut file = data(0, true);
    let mut b = Bits::default();
    b.sub(8, 0);
    b.put(10, 0);
    b.rice(0, 4096);
    for _ in 1..5 {
        b.rice(0, 0);
    }
    file.bytes.truncate(file.src.audio as usize);
    file.bytes.extend(simple(5, &b));
    file.src.extent = file.bytes.len() as u64;
    file.src.limits.frame_bytes = 1024;
    let (samples, cost) = count_all(&file, CAP).unwrap();
    assert_eq!(samples, 5);
    assert!(cost.requests > 1);
    assert!(cost.bytes > file.src.extent - file.src.audio);
    budget_fault(count_all(&file, Budget { requests: 1, ..CAP }).unwrap_err(), Counter::Requests);
    budget_fault(count_all(&file, Budget { work: cost.work - 1, ..CAP }).unwrap_err(), Counter::Work);
}

fn ambiguous_origin(historical: bool, declared: u16) -> Data {
    let second = if historical { 32 } else { 48 };
    let total = 48 + second + 5;
    let mut bytes = info(16, 64, 1, 16, 48000, u64::from(total));
    bytes[4] = 0;
    bytes.extend([0x83, 0, 0, 18]);
    let table = entry(0, 0, declared);
    bytes.extend(&table);
    let audio = bytes.len() as u64;
    let mut words = Vec::new();
    for (ordinal, block) in [48, second, 5].into_iter().enumerate() {
        let number = if historical { words.len() } else { ordinal };
        let mut bits = Bits::default();
        let values: Vec<i64> = (0..block).map(|i| 1000 * ordinal as i64 + i64::from(i) - 73).collect();
        words.extend(values.iter().map(|&v| v as i32));
        bits.raw(16, &values);
        bytes.extend(frame(false, number as u8, block, 0, &bits));
    }
    let src =
        Source { info: prefix42(&bytes).unwrap(), audio, extent: bytes.len() as u64, revision: REV, limits: Limits { frame_bytes: 144, ..LIMIT } };
    Data { src, bytes, words, table }
}

fn wide_memory<'a>(scratch: &'a mut [i64; 64], decoded: &'a mut [i32; 64], packed: &'a mut [u8; 2]) -> Workspace<'a> {
    Workspace { scratch, decoded, packed }
}

#[test]
fn sparse_origin_survives_second_header_classification() {
    for historical in [false, true] {
        let file = ambiguous_origin(historical, 48);
        let mut math = [0; 64];
        let mut samples = [0; 64];
        let mut pack = [0; 2];
        let mut op = verify(file.src, Some(table(&file.table)), &mut [], 1, wide_memory(&mut math, &mut samples, &mut pack), CAP).unwrap();
        let (report, _) = drive!(op, file, CAP).unwrap();
        assert_eq!((report.frames, report.samples), (3, file.words.len() as u64));
        let mut slots = [Point::default()];
        let loaded = load_table(file.src, table(&file.table), &mut slots).unwrap();
        for (target, index) in [(None, None), (Some(0), Some(loaded)), (Some(44), Some(loaded)), (Some(51), Some(loaded))] {
            let mut suffix = [0; 64];
            let mut cursor = Cursor::new(file.src, &mut suffix).unwrap();
            let first = target.unwrap_or(0) as usize;
            let mut out = vec![GUARD; 62 - first];
            let mut stage = vec![0; out.len()];
            let mut planes = [&mut out[..]];
            let mut op = cursor.read(target, index, &mut planes, &mut stage, wide_memory(&mut math, &mut samples, &mut pack), CAP).unwrap();
            let (landing, _) = drive!(op, file, CAP).unwrap();
            assert_eq!(landing.first, first as u64);
            assert_eq!(out, file.words[first..62]);
            assert_eq!(cursor.position(), 62);
        }
    }
}

#[test]
fn crossing_wrong_origin_block_still_refuses_governing_point() {
    for historical in [false, true] {
        let file = ambiguous_origin(historical, 47);
        let mut slots = [Point::default()];
        let loaded = load_table(file.src, table(&file.table), &mut slots).unwrap();
        let mut suffix = [0; 64];
        let mut cursor = Cursor::new(file.src, &mut suffix).unwrap();
        let mut out = [GUARD; 12];
        let mut planes = [&mut out[..]];
        let mut stage = [0; 12];
        let mut math = [0; 64];
        let mut samples = [0; 64];
        let mut pack = [0; 2];
        let mut op = cursor.read(Some(44), Some(loaded), &mut planes, &mut stage, wide_memory(&mut math, &mut samples, &mut pack), CAP).unwrap();
        let e = drive!(op, file, CAP).unwrap_err();
        assert_eq!((e.rule, e.byte, e.declared), ("T.Target", 46, Some(0)));
        assert_eq!((cursor.position(), out), (0, [GUARD; 12]));
    }
}

#[path = "trust.rs"]
mod trust;
