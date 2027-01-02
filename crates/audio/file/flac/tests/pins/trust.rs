use super::*;
use transit_audio_file_flac::Route;

#[test]
fn oversized_fixed_block_has_no_checked_end() {
    let prefix = info(16, 64, 1, 16, 48000, 0);
    let first = chunk(false, 0, 48);
    let mut second = chunk(false, 1, 49);
    // The checksum cannot establish a physical end. Size fails before the footer.
    *second.last_mut().unwrap() ^= 1;
    let mut d = decoder(&prefix, first.len() + second.len(), LIMIT);
    advance(&mut d, &first, 48);
    let e = refuse(&mut d, &second, "F.FixedSize");
    assert_eq!((e.observed, e.short_frame_end()), (None, None));
}

fn strict(file: &Data, cursor: &mut Cursor<'_>, target: Option<u64>, index: Option<Index<'_>>, out: &mut [i32]) -> Result<(Landing, Cost), Fault> {
    let mut mem = Memory::default();
    let mut stage = vec![0; out.len()];
    let mut planes = [&mut *out];
    let mut op = cursor.read_anchored(target, index, &mut planes, &mut stage, mem.workspace(), CAP)?;
    drive!(op, file, CAP)
}

#[test]
fn strict_evidence_survives_only_continuous_reads() {
    let file = data(96, true);
    let mut points = [Point::default(); 97];
    let loaded = load_table(file.src, table(&file.table), &mut points).unwrap();
    let mut prepared = [Point::default(); 4];
    let mut mem = Memory::default();
    let mut prep = verify(file.src, None, &mut prepared, 32, mem.workspace(), CAP).unwrap();
    let index = drive!(prep, file, CAP).unwrap().0.index;
    let mut second = Memory::default();
    let mut empty = verify(file.src, None, &mut [], 1, second.workspace(), CAP).unwrap();
    let none = drive!(empty, file, CAP).unwrap().0.index;
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD; 3];
    for untrusted in [None, Some(loaded), Some(none)] {
        bad(strict(&file, &mut c, Some(0), untrusted, &mut out), "S.Unanchored");
        assert_eq!((out, c.position()), ([GUARD; 3], 0));
    }
    let (origin, cost) = strict(&file, &mut c, None, None, &mut out).unwrap();
    assert_eq!(origin.evidence, Evidence::Anchored);
    assert_eq!(out, file.words[..3]);
    assert_eq!(cost.first_requests, Some(1));
    assert_eq!(cost.first_bytes, Some(cost.bytes));
    let (_, cost) = strict(&file, &mut c, None, None, &mut out).unwrap();
    assert_eq!((cost.first_requests, cost.first_bytes), (Some(0), Some(0)));
    assert_eq!(out, file.words[3..6]);
    for (hint, route) in [(None, Route::Bisection), (Some(loaded), Route::Table)] {
        let (landing, cost) = read(&file, &mut c, Some(1345), hint, &mut out, CAP).unwrap();
        assert_eq!((landing.route, landing.evidence), (route, Evidence::FrameChecked));
        assert_eq!(out, file.words[1345..1348]);
        if hint.is_none() {
            assert!(cost.probes > 0 && cost.candidates >= cost.probes);
            assert_eq!(cost.rejected, 0);
        }
        let mut next = [GUARD; 17];
        bad(strict(&file, &mut c, None, Some(index), &mut next), "S.Unanchored");
        assert_eq!((next, c.position()), ([GUARD; 17], 1348));
        let (forward, cost) = read(&file, &mut c, None, None, &mut next, CAP).unwrap();
        assert_eq!((forward.route, forward.evidence), (Route::Forward, Evidence::FrameChecked));
        assert_eq!(next, file.words[1348..1365]);
        assert_eq!(cost.probes, 0);
        bad(strict(&file, &mut c, None, None, &mut out), "S.Unanchored");
        assert_eq!(c.position(), 1365);
    }
    let (landing, cost) = strict(&file, &mut c, Some(983), Some(index), &mut out).unwrap();
    assert_eq!((landing.route, landing.evidence), (Route::Prepared, Evidence::Anchored));
    assert_eq!(cost.probes, 0);
    assert_eq!(out, file.words[983..986]);
    let mut next = [GUARD; 23];
    let (landing, _) = strict(&file, &mut c, None, None, &mut next).unwrap();
    assert_eq!((landing.route, landing.evidence), (Route::Forward, Evidence::Anchored));
    assert_eq!(next, file.words[986..1009]);
}

#[test]
fn table_row_domains_and_exact_short_tail() {
    let file = data(8, true);
    let unknown = data(8, false);
    let mut slots = [Point::default(); 1];
    for (src, row) in [
        (unknown.src, entry(16, 42, 0)),
        (file.src, entry(16, 42, 17)),
        (unknown.src, entry(1 << 36, 42, 16)),
        (file.src, entry(0, 42, 16)),
        (file.src, entry(16, 0, 16)),
        (file.src, entry(128, 336, 6)),
    ] {
        let e = bad_table(src, &row, &mut slots);
        assert!(matches!(e.rule, "T.Target" | "T.Offset"));
        assert_eq!((e.byte, e.declared), (46, Some(0)));
    }
    let tail = entry(128, 336, 5);
    let index = load_table(file.src, table(&tail), &mut slots).unwrap();
    assert_eq!(index.points()[0].block, 5);
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD; 5];
    read(&file, &mut c, Some(128), Some(index), &mut out, CAP).unwrap();
    assert_eq!(out, file.words[128..]);
    assert_eq!(bad_table(file.src, &tail[..9], &mut slots).rule, "T.Length");
    let mut src = file.src;
    src.limits.metadata_bytes = src.audio - 4;
    load_table(src, table(&file.table), &mut slots).unwrap();
    src.limits.metadata_bytes = file.table.len() as u64 - 1;
    let e = bad_table(src, &file.table, &mut slots);
    assert_eq!(e.byte, 46);
    budget_fault(e, Counter::MetadataBytes);
}

#[test]
fn thinned_seek_fault_keeps_physical_row() {
    let file = data(31, true);
    let mut slots = [Point::default(); 4];
    let index = load_table(file.src, table(&file.table), &mut slots).unwrap();
    let retained = index.points()[2];
    let row = retained.sample / 16;
    assert!(row > 2);
    let at = row as usize * 18;
    for block in [0, 16] {
        let mut payload = file.table.clone();
        payload[at..at + 18].copy_from_slice(&entry(retained.sample, row * 42 + 1, block));
        let e = if block == 0 {
            bad_table(file.src, &payload, &mut slots)
        } else {
            let index = load_table(file.src, table(&payload), &mut slots).unwrap();
            let mut suffix = [0; 16];
            let mut c = Cursor::new(file.src, &mut suffix).unwrap();
            let mut out = [GUARD; 2];
            let fault = read(&file, &mut c, Some(retained.sample + 1), Some(index), &mut out, CAP).unwrap_err();
            assert_eq!((c.position(), out), (0, [GUARD; 2]));
            fault
        };
        assert_eq!((e.rule, e.byte, e.declared), ("T.Target", 46 + row * 18, Some(row)));
    }
}

#[test]
fn verification_requires_even_skipped_and_unconsumed_points() {
    let mut file = data(8, false);
    file.bytes.truncate(file.src.audio as usize + 8 * 42);
    file.src.extent = file.bytes.len() as u64;
    let mut pending = file.table[..8 * 18].to_vec();
    pending.extend(entry(144, 7 * 42 + 1, 16));
    let behind = [entry(0, 0, 16), entry(31, 85, 16)].concat();
    for (payload, row) in [(behind, 1), (pending, 8)] {
        let mut slots = [Point::default(); 1];
        load_table(file.src, table(&payload), &mut slots).unwrap();
        let mut mem = Memory::default();
        let mut op = verify(file.src, Some(table(&payload)), &mut [], 1, mem.workspace(), CAP).unwrap();
        let e = drive!(op, file, CAP).err().unwrap();
        assert_eq!((e.rule, e.byte, e.declared), ("T.Target", 46 + 18 * row, Some(row)));
        if row == 1 {
            assert!(op.cost().frames < 8);
        } else {
            assert_eq!(op.cost().frames, 8);
        }
    }
}
#[test]
fn verify_and_cursor_require_complete_storage() {
    let mut file = data(2, true);
    file.bytes[26..42].fill(1);
    file.src.info = prefix42(&file.bytes).unwrap();
    for (decoded, packed, stride) in [(15, 2, 1), (16, 1, 1), (16, 2, 0)] {
        let mut mem = Memory::default();
        let mut slots = [Point::default(); 3];
        let ws = Workspace { decoded: &mut mem.samples[..decoded], scratch: &mut mem.math, packed: &mut mem.pack[..packed] };
        let e = match verify(file.src, None, &mut slots, stride, ws, CAP) {
            Err(e) => e,
            Ok(_) => panic!("accepted invalid verification storage"),
        };
        assert_eq!(e.rule, "B.Storage");
    }
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    for n in [0, 1, 2] {
        let mut mem = Memory::default();
        let mut a = [GUARD; 2];
        let mut b = [GUARD; 2];
        let mut planes = [&mut a[..], &mut b[..]];
        let mut stage = [0; 4];
        let decoded = if n == 1 { 15 } else { 16 };
        let ws = Workspace { decoded: &mut mem.samples[..decoded], scratch: &mut mem.math, packed: &mut [] };
        let e = match c.read(None, None, &mut planes[..n], &mut stage, ws, CAP) {
            Err(e) => e,
            Ok(mut op) => drive!(op, file, CAP).unwrap_err(),
        };
        assert_eq!(e.rule, "B.Storage");
        assert_eq!((a, b, c.position()), ([GUARD; 2], [GUARD; 2], 0));
    }
}

#[test]
fn read_counters_separate_frame_and_operation_limits() {
    let mut file = data(12, true);
    for (span, bytes, work, counter) in [
        (0, CAP.bytes, CAP.work, Counter::FrameBytes),
        (41, CAP.bytes, CAP.work, Counter::FrameBytes),
        (64, 41, CAP.work, Counter::Bytes),
        (64, CAP.bytes, 335, Counter::Work),
    ] {
        file.src.limits.frame_bytes = span;
        let mut suffix = [0; 16];
        let mut c = Cursor::new(file.src, &mut suffix).unwrap();
        let mut out = [GUARD; 3];
        let cap = Budget { bytes, work, ..CAP };
        let e = read(&file, &mut c, None, None, &mut out, cap).unwrap_err();
        budget_fault(e, counter);
        assert_eq!((c.position(), out), (0, [GUARD; 3]));
    }
}

fn change_ordinal(file: &mut Data, n: usize, ordinal: u8) {
    let pos = file.src.audio as usize + n * 42;
    let frame = &mut file.bytes[pos..pos + 42];
    frame[4] = ordinal;
    frame[6] = remainder(&frame[..6], 8, 7) as u8;
    repair(frame);
}

#[test]
fn sparse_table_walk_checks_intervening_numbers_without_probes() {
    // The walk from row 16 must encounter the discontinuity before
    // the target, even though the edited run is internally consecutive.
    for start in [0, 8, 81] {
        let mut file = data(96, true);
        for i in 0..5 {
            change_ordinal(&mut file, 48 + i, start + i as u8);
        }
        let payload = [entry(256, 16 * 42, 16), entry(1280, 80 * 42, 16)].concat();
        let mut slots = [Point::default(); 2];
        let loaded = load_table(file.src, table(&payload), &mut slots).unwrap();
        let mut suffix = [0; 16];
        let mut c = Cursor::new(file.src, &mut suffix).unwrap();
        let mut out = [GUARD; 2];
        let mut planes = [&mut out[..]];
        let mut mem = Memory::default();
        let mut stage = [0; 2];
        let ws = mem.workspace();
        let mut op = c.read(Some(1100), Some(loaded), &mut planes, &mut stage, ws, CAP).unwrap();
        let result = drive!(op, file, CAP);
        let cost = op.cost();
        assert!(result.is_err(), "{result:?}");
        assert_eq!((cost.probes, cost.rejected), (0, 0));
        assert_eq!((c.position(), out), (0, [GUARD; 2]));
    }
}

#[test]
fn probe_budget_does_not_turn_into_rejection() {
    let file = data(96, true);
    // Learn the work already spent when the first distant scan is issued.
    let mut used = 0;
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    for mode in 0..3 {
        let cap = match mode {
            0 => CAP,
            1 => Budget { work: used + 8 * 48, ..CAP },
            _ => Budget { candidates: 1, ..CAP },
        };
        let mut out = [GUARD; 3];
        let mut planes = [&mut out[..]];
        let mut mem = Memory::default();
        let mut stage = [0; 3];
        let ws = mem.workspace();
        let mut op = c.read(Some(1411), None, &mut planes, &mut stage, ws, cap).unwrap();
        if mode == 0 {
            let mut input = None;
            loop {
                let Step::Read { offset, len } = op.step(REV, input).unwrap() else { panic!("missing probe") };
                if offset > file.src.audio + 1024 {
                    used = op.cost().work;
                    break;
                }
                input = Some(&file.bytes[offset as usize..offset as usize + len]);
            }
        } else {
            let e = drive!(op, file, cap).unwrap_err();
            let cost = op.cost();
            assert_eq!(cost.rejected, 0);
            if mode == 1 {
                budget_fault(e, Counter::Work);
            } else {
                budget_fault(e, Counter::Candidates);
                assert_eq!(cost.candidates, 1);
            }
        }
        assert_eq!((c.position(), out), (0, [GUARD; 3]));
    }
}

#[test]
fn origin_and_table_landing_have_distinct_evidence() {
    let file = data(4, true);
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD; 19];
    let (_, cost) = read(&file, &mut c, Some(0), None, &mut out[..3], CAP).unwrap();
    assert_eq!(cost.work, 392);
    let (origin, cost) = read(&file, &mut c, Some(0), None, &mut out, CAP).unwrap();
    assert_eq!((origin.route, origin.evidence), (Route::Origin, Evidence::Anchored));
    assert_eq!(out, file.words[..19]);
    assert_eq!(cost.first_requests, Some(1));
    assert!(cost.requests > 1);
    let mut slots = [Point::default(); 5];
    let loaded = load_table(file.src, table(&file.table), &mut slots).unwrap();
    let (landing, _) = read(&file, &mut c, Some(35), Some(loaded), &mut out, CAP).unwrap();
    assert_eq!((landing.route, landing.evidence), (Route::Table, Evidence::FrameChecked));
    assert_eq!(out, file.words[35..54]);
}

#[test]
fn midpoint_may_not_restart_at_sample_zero() {
    let mut file = data(96, false);
    // With the first 42-byte frame behind us, the midpoint falls
    // between frames 48 and 49. Neither later frame can be the origin.
    for i in 0..4 {
        change_ordinal(&mut file, 49 + i, i as u8);
    }
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD; 2];
    let mut planes = [&mut out[..]];
    let mut mem = Memory::default();
    let mut stage = [0; 2];
    let ws = mem.workspace();
    let mut op = c.read(Some(1321), None, &mut planes, &mut stage, ws, CAP).unwrap();
    let result = drive!(op, file, CAP);
    let cost = op.cost();
    assert!(result.is_err(), "{result:?}");
    assert!(cost.probes > 0 && cost.rejected > 0, "{cost:?}");
    assert_eq!((c.position(), out), (0, [GUARD; 2]));
}

#[test]
fn a_bad_table_anchor_cannot_be_bypassed_by_a_search_jump() {
    let file = data(96, true);
    let payload = [entry(256, 16 * 42 + 1, 16), entry(1280, 80 * 42, 16)].concat();
    let mut slots = [Point::default(); 2];
    let loaded = load_table(file.src, table(&payload), &mut slots).unwrap();
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD; 2];
    let e = read(&file, &mut c, Some(1100), Some(loaded), &mut out, CAP).unwrap_err();
    assert_eq!((e.rule, e.byte, e.declared), ("T.Target", 46, Some(0)));
    assert_eq!((c.position(), out), (0, [GUARD; 2]));
}

#[test]
fn search_refuses_locally_consecutive_pairs_outside_bracket() {
    // The first probe finds frame 49. Going right sets a lower bound
    // of 50, going left an exclusive upper bound of 49. Include a
    // third header so a midpoint just inside a frame still encounters
    // a consecutive pair with correct header and frame checksums.
    for (at, ordinal, target) in [(73, 46, 1411usize), (25, 49, 173)] {
        let mut file = data(96, true);
        for i in 0..3 {
            change_ordinal(&mut file, at + i, ordinal + i as u8);
        }
        let mut suffix = [0; 16];
        let mut c = Cursor::new(file.src, &mut suffix).unwrap();
        let mut out = [GUARD; 2];
        let mut planes = [&mut out[..]];
        let mut mem = Memory::default();
        let mut stage = [0; 2];
        let ws = mem.workspace();
        let mut op = c.read(Some(target as u64), None, &mut planes, &mut stage, ws, CAP).unwrap();
        let result = drive!(op, file, CAP);
        let cost = op.cost();
        assert!(cost.probes >= 2 && cost.rejected > 0, "frame {at}: {cost:?}");
        assert!(cost.candidates > cost.rejected, "frame {at}: {cost:?}");
        match result {
            Err(_) => assert_eq!((c.position(), out), (0, [GUARD; 2])),
            Ok((landing, _)) => {
                assert_eq!((landing.first, landing.samples), (target as u64, 2));
                assert_eq!(landing.evidence, Evidence::FrameChecked);
                assert_eq!(out, file.words[target..target + 2]);
                assert_eq!(c.position(), target as u64 + 2);
            }
        }
    }
}

#[test]
fn first_frame_cost_and_zero_candidate_boundary() {
    let mut file = data(96, true);
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD; 16];
    let (_, cost) = read(&file, &mut c, None, None, &mut out, CAP).unwrap();
    assert_eq!((cost.requests, cost.frames, cost.work), (1, 1, 336));
    assert_eq!(out, file.words[..16]);
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let cap = Budget { candidates: 0, ..CAP };
    let mut mem = Memory::default();
    let mut stage = [0; 16];
    let mut planes = [&mut out[..]];
    let ws = mem.workspace();
    let mut op = c.read(Some(1411), None, &mut planes, &mut stage, ws, cap).unwrap();
    budget_fault(drive!(op, file, cap).unwrap_err(), Counter::Candidates);
    assert_eq!(op.cost().requests, 1);
    file.src.limits.frame_bytes = 41;
    let mut d = Decoder::new(file.src.info, file.src.audio, file.src.extent, file.src.limits);
    budget_fault(refuse(&mut d, &file.bytes[file.src.audio as usize..], "B.Budget"), Counter::FrameBytes);
}

#[test]
fn midpoint_scan_resumes_one_byte_after_false_sync() {
    let mut file = data(96, true);
    let mid = file.src.audio as usize + 2047;
    // FF FA differs from sync by the reserved bit. FF F8 is a real
    // sync prefix followed by an invalid header.
    file.bytes[mid..mid + 6].copy_from_slice(&[255, 250, 255, 248, 0, 0]);
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD; 2];
    let mut planes = [&mut out[..]];
    let mut mem = Memory::default();
    let mut stage = [0; 2];
    let ws = mem.workspace();
    let mut op = c.read(Some(1411), None, &mut planes, &mut stage, ws, CAP).unwrap();
    let mut input = None;
    for pos in [file.src.audio as usize, mid, mid + 2, mid + 3] {
        let Step::Read { offset, len } = op.step(REV, input).unwrap() else { panic!("expected read at {pos}") };
        assert_eq!(offset, pos as u64);
        input = Some(&file.bytes[pos..pos + len]);
    }
    assert_eq!(op.cost().rejected, 1);
}

#[test]
fn walk_cannot_reach_upper_sample_before_its_byte_offset() {
    let mut file = data(8, false);
    change_ordinal(&mut file, 5, 3);
    change_ordinal(&mut file, 6, 4);
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD];
    bad(read(&file, &mut c, Some(32), None, &mut out, CAP), "B.Unresolved");
    assert_eq!((c.position(), out), (0, [GUARD]));
}

#[test]
fn table_jump_to_declared_last_block_must_reach_physical_end() {
    let mut file = data(4, true);
    file.src.info = prefix42(&info(16, 16, 1, 16, 48000, 32)).unwrap();
    let payload = entry(16, 42, 16);
    let mut slots = [Point::default()];
    let loaded = load_table(file.src, table(&payload), &mut slots).unwrap();
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD];
    let e = read(&file, &mut c, Some(17), Some(loaded), &mut out, CAP).unwrap_err();
    assert_eq!((e.rule, e.byte, e.declared), ("T.Target", 46, Some(0)));
    assert_eq!((c.position(), out), (0, [GUARD]));
}

#[test]
fn lone_origin_uses_the_same_bounded_search_as_no_table() {
    let file = data(96, true);
    let mut slots = [Point::default()];
    let payload = entry(0, 0, 16);
    let loaded = load_table(file.src, table(&payload), &mut slots).unwrap();
    let mut baseline = None;
    for index in [None, Some(loaded)] {
        let mut suffix = [0; 16];
        let mut c = Cursor::new(file.src, &mut suffix).unwrap();
        let mut out = [GUARD; 19];
        let cap = Budget { requests: 32, ..CAP };
        let (landing, cost) = read(&file, &mut c, Some(1350), index, &mut out, cap).unwrap();
        assert_eq!((landing.route, landing.evidence), (Route::Bisection, Evidence::FrameChecked));
        assert_eq!(out, file.words[1350..1369]);
        assert!(cost.probes > 0);
        let observed = (cost.requests, cost.bytes, cost.probes);
        if let Some(expected) = baseline {
            assert_eq!(observed, expected);
        }
        baseline = Some(observed);
        let mut next = [GUARD; 2];
        bad(strict(&file, &mut c, None, None, &mut next), "S.Unanchored");
        assert_eq!((c.position(), next), (1369, [GUARD; 2]));
    }
}

#[test]
fn excessive_total_is_checked_even_without_a_digest() {
    let mut file = data(4, true);
    let prefix = info(16, 16, 1, 16, 48000, 70);
    file.bytes[8..42].copy_from_slice(&prefix[8..42]);
    file.src.info = prefix42(&file.bytes).unwrap();
    assert!(file.src.info.digest().is_none());
    bad(count_all(&file, CAP), "F.Total");
    let mut mem = Memory::default();
    let mut op = verify(file.src, None, &mut [], 1, mem.workspace(), CAP).unwrap();
    let fault = drive!(op, file, CAP).err().unwrap();
    assert_eq!(fault.rule, "F.Total");
}

fn dense_ambiguous(historical: bool) -> Data {
    let mut file = ambiguous_origin(historical, 48);
    let second = if historical { 32 } else { 48 };
    file.table.extend(entry(48, 106, second));
    file.table.extend(entry(48 + u64::from(second), 116 + 2 * u64::from(second), 5));
    file.bytes[45] = 54;
    file.bytes.splice(46..64, file.table.iter().copied());
    file.src.audio += 36;
    file.src.extent += 36;
    file
}

fn read_ambiguous_point(file: &Data, index: Index<'_>, target: u64) -> Result<(), Fault> {
    let mut suffix = [0; 64];
    let mut cursor = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD; 2];
    let mut stage = [0; 2];
    let mut planes = [&mut out[..]];
    let mut math = [0; 64];
    let mut samples = [0; 64];
    let mut pack = [0; 2];
    let ws = wide_memory(&mut math, &mut samples, &mut pack);
    let mut op = cursor.read(Some(target), Some(index), &mut planes, &mut stage, ws, CAP)?;
    match drive!(op, file, CAP) {
        Ok((landing, _)) => {
            assert_eq!(landing.first, target);
            assert_eq!(out, file.words[target as usize..target as usize + 2]);
            Ok(())
        }
        Err(e) => {
            assert_eq!(op.cost().frames, 1);
            assert_eq!((cursor.position(), out), (0, [GUARD; 2]));
            Err(e)
        }
    }
}

#[test]
fn every_dense_point_agrees_with_resolved_numbering() {
    for historical in [false, true] {
        let file = dense_ambiguous(historical);
        let mut slots = [Point::default(); 3];
        let index = load_table(file.src, table(&file.table), &mut slots).unwrap();
        assert_eq!(index.points().len(), 3);
        for p in index.points() {
            read_ambiguous_point(&file, index, p.sample + 1).unwrap();
        }
        let mut math = [0; 64];
        let mut samples = [0; 64];
        let mut pack = [0; 2];
        let ws = wide_memory(&mut math, &mut samples, &mut pack);
        let mut op = verify(file.src, Some(table(&file.table)), &mut [], 1, ws, CAP).unwrap();
        assert_eq!(drive!(op, file, CAP).unwrap().0.frames, 3);
        let second = if historical { 32 } else { 48 };
        for row in [entry(47, 106, second), entry(48, 105, second)] {
            let index = load_table(file.src, table(&row), &mut slots).unwrap();
            let e = bad(read_ambiguous_point(&file, index, 49), "T.Target");
            assert_eq!((e.byte, e.declared), (46, Some(0)));
        }
    }
}

#[test]
fn short_table_point_must_be_final_and_reach_known_total() {
    let file = data(4, true);
    let unknown = data(4, false);
    let mut slots = [Point::default(); 2];
    let last = entry(64, 168, 5);
    load_table(file.src, table(&last), &mut slots).unwrap();
    let premature = entry(64, 168, 4);
    let e = bad_table(file.src, &premature, &mut slots);
    assert_eq!((e.rule, e.declared), ("T.Target", Some(0)));
    let nonlast = [entry(16, 42, 5), last].concat();
    let e = bad_table(unknown.src, &nonlast, &mut slots);
    assert_eq!(e.rule, "T.Target");
    let at_end = entry(64, file.src.extent - file.src.audio, 5);
    let e = bad_table(file.src, &at_end, &mut slots);
    assert_eq!((e.rule, e.declared), ("T.Offset", Some(0)));
}

#[test]
fn successor_header_exhausts_bytes_with_work_available() {
    let mut file = data(4, true);
    file.src.limits.frame_bytes = 42;
    let mut suffix = [0; 16];
    let mut c = Cursor::new(file.src, &mut suffix).unwrap();
    let mut out = [GUARD; 3];
    let mut planes = [&mut out[..]];
    let mut stage = [0; 3];
    let mut mem = Memory::default();
    let cap = Budget { bytes: 43, ..CAP };
    let mut op = c.read(Some(0), None, &mut planes, &mut stage, mem.workspace(), cap).unwrap();
    let Step::Read { offset, len } = op.step(REV, None).unwrap() else { panic!("missing first frame") };
    assert_eq!((offset, len), (file.src.audio, 42));
    let mut input = &file.bytes[offset as usize..offset as usize + len];
    loop {
        match op.step(REV, Some(input)) {
            Ok(Step::Read { offset, len }) => {
                assert_eq!((offset, len), (file.src.audio + 42, 1));
                assert_eq!((op.cost().requests, op.cost().bytes), (2, 43));
                input = &file.bytes[offset as usize..offset as usize + len];
            }
            Ok(Step::Done(_)) => panic!("missing successor proof"),
            Err(e) => {
                budget_fault(e, Counter::Bytes);
                break;
            }
        }
    }
    assert_eq!((c.position(), out), (0, [GUARD; 3]));
}

#[test]
fn strict_index_checks_precede_requests_and_point_to_byte_zero() {
    let file = data(4, true);
    let mut slots = [Point::default(); 5];
    let mut mem = Memory::default();
    let mut prep = verify(file.src, None, &mut slots, 1, mem.workspace(), CAP).unwrap();
    let index = drive!(prep, file, CAP).unwrap().0.index;
    let src = Source { revision: REV + 1, ..file.src };
    let mut suffix = [0; 16];
    let mut cursor = Cursor::new(src, &mut suffix).unwrap();
    for (hint, rule) in [(None, "S.Unanchored"), (Some(index), "S.Changed")] {
        let mut out = [GUARD; 3];
        let mut planes = [&mut out[..]];
        let mut stage = [0; 3];
        let mut work = Memory::default();
        let e = match cursor.read_anchored(Some(19), hint, &mut planes, &mut stage, work.workspace(), CAP) {
            Err(e) => e,
            Ok(mut op) => op.step(src.revision, None).err().unwrap(),
        };
        assert_eq!((e.rule, e.byte), (rule, 0));
        assert_eq!((cursor.position(), out), (0, [GUARD; 3]));
    }
}
