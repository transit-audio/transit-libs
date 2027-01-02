use super::*;

const KEY: Key = Key {
    id: *b"0123456789abcdef",
    generation: 0x1234_5678_9abc_def0,
    digest: *b"abcdefghijklmnopqrstuvwxyz012345",
    max: 3,
    header: 80,
    stride: 3,
    frames: 20,
    extent: 140,
    bases: [173, u64::MAX - 97],
};
const UNKNOWN: History = History { ack: Ack::Unknown, pending: Pending::Unknown };
const CLEAR: Slot<'static> = Slot { marker: Some(0), body: &[] };

fn published(body: &[u8]) -> Slot<'_> {
    Slot { marker: Some(0xa5), body }
}

fn rec(sequence: u64, frames: u64) -> Record {
    Record { sequence, frames, end: 80 + frames * 3 }
}

// Long division in normal polynomial order, feeding each octet low bit first.
fn checksum(bytes: &[u8]) -> u32 {
    let mut rem = u32::MAX;
    for &byte in bytes {
        for bit in 0..8 {
            let carry = (rem >> 31) ^ u32::from((byte >> bit) & 1);
            rem <<= 1;
            if carry == 1 {
                rem ^= 0x1edc_6f41;
            }
        }
    }
    !rem.reverse_bits()
}

fn seal(mut bytes: [u8; 96]) -> [u8; 96] {
    let crc = checksum(&bytes[..92]);
    bytes[92..].copy_from_slice(&crc.to_le_bytes());
    bytes
}

fn wire(key: Key, record: Record) -> [u8; 96] {
    let mut bytes = [0; 96];
    bytes[..8].copy_from_slice(b"WRCP\x01\x00\x61\x00");
    bytes[8..24].copy_from_slice(&key.id);
    bytes[24..32].copy_from_slice(&key.generation.to_le_bytes());
    bytes[32..64].copy_from_slice(&key.digest);
    bytes[64..72].copy_from_slice(&record.sequence.to_le_bytes());
    bytes[72..80].copy_from_slice(&record.frames.to_le_bytes());
    bytes[80..88].copy_from_slice(&record.end.to_le_bytes());
    bytes[88..92].copy_from_slice(&key.max.to_le_bytes());
    seal(bytes)
}

#[test]
fn all_wire_bytes_and_crc_coverage() {
    assert_eq!(checksum(b"123456789"), 0xe306_9283);
    let key = Key { max: 0x7654_3210, frames: u64::MAX / 4, extent: u64::MAX, ..KEY };
    for r in [rec(0, 0), rec(0x0102_0304_0506_0708, 0x1020_3040_5060_7080)] {
        let bytes = wire(key, r);
        assert_eq!(encode(key, r), bytes);
        assert_eq!(select(key, r.end, [CLEAR, published(&bytes)], UNKNOWN).unwrap().record, r);
        for bit in 64..768 {
            let mut bad = bytes;
            bad[bit / 8] ^= 1 << (bit % 8);
            let err = select(key, r.end, [CLEAR, published(&bad)], UNKNOWN).unwrap_err();
            assert_eq!(err.fault, Fault::Crc);
            assert_eq!(err.offset, Some(key.bases[1] + 92));
            assert_eq!(err.observed, Some(u128::from(u32::from_le_bytes(bad[92..].try_into().unwrap()))));
            assert_eq!(err.required, Some(u128::from(checksum(&bad[..92]))));
        }
    }
}

fn reject(slots: [Slot<'_>; 2], index: usize, at: u64, fault: Fault) -> Issue {
    let issue = select(KEY, 999, slots, UNKNOWN).unwrap_err();
    assert_eq!(issue.fault, fault);
    assert_eq!(issue.slot, Some(index));
    assert_eq!(issue.offset, Some(KEY.bases[index] + at));
    issue
}

#[test]
fn stable_reads_and_ignored_bodies() {
    let good = wire(KEY, rec(1, 2));
    let garbage = [0xff; 97];
    for index in 0..2 {
        let mut slots = [published(&good); 2];
        for marker in [None, Some(1), Some(0xa4), Some(0xff)] {
            slots[index] = Slot { marker, body: &[] };
            let issue = reject(slots, index, 96, Fault::Marker);
            assert_eq!(issue.observed, marker.map(u128::from));
        }
        for n in 0..=97 {
            slots[index] = Slot { marker: Some(0), body: &garbage[..n] };
            assert_eq!(select(KEY, 86, slots, UNKNOWN).unwrap().slot, 1 - index);
            slots[index].marker = Some(0xa5);
            if n < 96 {
                let issue = reject(slots, index, n as u64, Fault::Body);
                assert_eq!((issue.observed, issue.required), (Some(n as u128), Some(96)));
            } else if n == 97 {
                assert_eq!(select(KEY, 86, slots, UNKNOWN).unwrap_err().fault, Fault::Body);
            }
        }
    }
    reject([published(&[]), Slot { marker: None, body: &[] }], 0, 0, Fault::Body);
}

#[test]
fn envelope_order_even_for_old_epochs() {
    let good = wire(KEY, rec(1, 2));
    let old = Key { generation: 1, max: 99, digest: [0xff; 32], ..KEY };
    let impossible = Record { sequence: 0, frames: u64::MAX, end: 0 };
    let stale = wire(old, impossible);
    for slots in [[CLEAR, CLEAR], [CLEAR, published(&stale)], [published(&stale); 2]] {
        assert_eq!(
            select(KEY, 999, slots, UNKNOWN),
            Err(Issue { fault: Fault::NoCurrent, slot: None, offset: None, observed: None, required: None })
        );
    }
    for index in 0..2 {
        let mut slots = [published(&good); 2];
        slots[index] = published(&stale);
        assert_eq!(select(KEY, 999, slots, UNKNOWN).unwrap().slot, 1 - index);
        for (at, fault, width) in [(0, Fault::Magic, 4), (4, Fault::Version, 2), (6, Fault::Length, 2)] {
            let mut bad = stale;
            bad[at..8].fill(0);
            let mut pair = [published(&good); 2];
            pair[index] = published(&bad);
            let issue = reject(pair, index, at as u64, fault);
            let expected = (0..width).fold(0u128, |v, j| v | (u128::from(good[at + j]) << (8 * j)));
            assert_eq!((issue.observed, issue.required), (Some(0), Some(expected)));
        }
        for (key, at, fault) in [
            (Key { id: [0; 16], generation: 0, ..old }, 8, Fault::Id),
            (Key { id: [1; 16], ..old }, 8, Fault::Id),
            (Key { generation: 0, max: 0, ..old }, 24, Fault::Generation),
            (Key { generation: KEY.generation + 1, ..old }, 24, Fault::Generation),
            (Key { max: 0, ..old }, 88, Fault::Maximum),
            (Key { generation: KEY.generation, ..old }, 32, Fault::Digest),
            (Key { max: 4, ..KEY }, 88, Fault::Maximum),
        ] {
            let bad = wire(key, impossible);
            let mut pair = [published(&good); 2];
            pair[index] = published(&bad);
            let issue = reject(pair, index, at, fault);
            if fault == Fault::Id {
                assert_eq!(issue.observed, Some(u128::from_le_bytes(key.id)));
                assert_eq!(issue.required, Some(u128::from_le_bytes(KEY.id)));
            }
        }
    }
}

#[test]
fn current_checks_preclude_fallback_in_either_direction() {
    let good = wire(KEY, rec(3, 7));
    for (r, fault, at) in [
        (rec(0, 1), Fault::Pairing, 72),
        (rec(1, 0), Fault::Pairing, 72),
        (rec(3, 2), Fault::Count, 72),
        (rec(2, 7), Fault::Count, 72),
        (rec(7, 21), Fault::Count, 72),
        (Record { end: 103, ..rec(4, 8) }, Fault::End, 80),
        (rec(3, 8), Fault::Duplicate, 72),
        (rec(5, 7), Fault::Gap, 64),
        (rec(4, 6), Fault::Increase, 72),
        (rec(4, 7), Fault::Increase, 72),
        (rec(4, 11), Fault::Increase, 72),
    ] {
        let bad = wire(KEY, r);
        reject([published(&good), published(&bad)], 1, at, fault);
        reject([published(&bad), published(&good)], usize::from(fault == Fault::Duplicate), at, fault);
    }
    let newest = wire(KEY, rec(4, 10));
    let slots = [published(&newest), published(&good)];
    let issue = select(KEY, 109, slots, UNKNOWN).unwrap_err();
    assert_eq!((issue.fault, issue.slot, issue.offset), (Fault::End, Some(0), Some(KEY.bases[0] + 80)));
    assert_eq!(select(KEY, 110, slots, UNKNOWN).unwrap().record, rec(4, 10));
}

#[test]
fn padding_and_widened_products() {
    let key = Key { extent: 83, ..KEY };
    let odd = wire(key, rec(1, 1));
    let slots = [CLEAR, published(&odd)];
    let issue = select(key, 83, slots, UNKNOWN).unwrap_err();
    assert_eq!((issue.fault, issue.offset), (Fault::Extent, Some(key.bases[1] + 80)));
    assert_eq!((issue.observed, issue.required), (Some(84), Some(83)));
    assert!(select(Key { extent: 84, ..key }, u64::MAX, slots, UNKNOWN).is_ok());
    let wide = Key { stride: 1, max: u32::MAX, frames: u64::MAX, extent: u64::MAX, ..KEY };
    let n = 1u64 << 63;
    let r = Record { sequence: n, frames: n + 1, end: n + 81 };
    let bytes = wire(wide, r);
    assert!(select(wide, r.end, [published(&bytes), CLEAR], UNKNOWN).is_ok());
    let last = Record { sequence: n, frames: u64::MAX - 80, end: u64::MAX };
    let bytes = wire(wide, last);
    let slots = [published(&bytes), CLEAR];
    assert_eq!(select(wide, u64::MAX, slots, UNKNOWN).unwrap_err().fault, Fault::Extent);
    let wrapped = wire(wide, Record { end: 82, ..r });
    assert_eq!(select(Key { stride: 2, ..wide }, 82, [published(&wrapped), CLEAR], UNKNOWN).unwrap_err().fault, Fault::End);
}

// Enumerate paths in a tiny append graph instead of checking inequalities.
fn reachable(n: u64, f: u64) -> bool {
    if n == 0 {
        return f == 0;
    }
    (1..=3).any(|p| f >= p && reachable(n - 1, f - p))
}

fn choose(a: Record, b: Record) -> Result<usize, Fault> {
    for r in [a, b] {
        if !reachable(r.sequence, r.frames) {
            return Err(if r.sequence == 0 || r.frames == 0 { Fault::Pairing } else { Fault::Count });
        }
    }
    if a == b {
        return Ok(0);
    }
    if a.sequence == b.sequence {
        return Err(Fault::Duplicate);
    }
    let (prev, next, index) = if a.sequence < b.sequence { (a, b, 1) } else { (b, a, 0) };
    if prev.sequence + 1 != next.sequence {
        return Err(Fault::Gap);
    }
    if (1..=3).any(|p| prev.frames + p == next.frames) { Ok(index) } else { Err(Fault::Increase) }
}

#[test]
fn compare_every_small_pair_to_append_graph() {
    let candidates = || (0..=4).flat_map(|n| (0..=13).map(move |f| rec(n, f)));
    for a in candidates() {
        let first = wire(KEY, a);
        for b in candidates() {
            let second = wire(KEY, b);
            let expected = choose(a, b).map(|slot| Selected { slot, record: [a, b][slot], exposure: Exposure::Uncertain(3) });
            assert_eq!(select(KEY, 999, [published(&first), published(&second)], UNKNOWN).map_err(|i| i.fault), expected, "{a:?} {b:?}");
        }
    }
}

fn append(start: u64, frames: u32) -> Pending {
    Pending::Append { start, frames }
}

#[test]
fn evidence_cross_product_with_previous_publication() {
    let a = wire(KEY, rec(2, 4));
    let b = wire(KEY, rec(3, 6));
    let slots = [published(&a), published(&b)];
    for ack in [Ack::Unknown, Ack::AtLeast(4), Ack::AtLeast(6), Ack::AtLeast(7), Ack::Exact(4), Ack::Exact(6), Ack::Exact(7)] {
        for pending in
            [Pending::None, Pending::Unknown, append(4, 2), append(6, 3), append(5, 1), append(3, 3), append(6, 0), append(6, 4), append(5, 2)]
        {
            let actual = select(KEY, 999, slots, History { ack, pending });
            let expected = match (ack, pending) {
                (Ack::AtLeast(7) | Ack::Exact(7), _) => Err(Fault::Acknowledgment),
                (Ack::Exact(4), Pending::Unknown | Pending::None) => Err(Fault::Acknowledgment),
                (Ack::Exact(4), Pending::Append { start: 4, frames: 2 }) | (Ack::Exact(6), Pending::None) => Ok(Exposure::Whole),
                (Ack::Exact(6), Pending::Unknown) => Ok(Exposure::Uncertain(3)),
                (Ack::Exact(6), Pending::Append { start: 6, frames: 3 }) => Ok(Exposure::Missing(3)),
                (
                    Ack::Unknown | Ack::AtLeast(_),
                    Pending::Unknown | Pending::None | Pending::Append { start: 4, frames: 2 } | Pending::Append { start: 6, frames: 3 },
                ) => Ok(Exposure::Uncertain(3)),
                _ => Err(Fault::Pending),
            };
            assert_eq!(actual.map(|s| s.exposure).map_err(|i| i.fault), expected, "{ack:?} {pending:?}");
        }
    }
}

#[test]
fn pending_needs_a_possible_transaction_even_without_a_predecessor_slot() {
    for (r, start, p) in [(rec(0, 0), 0, 1), (rec(2, 2), 0, 2), (rec(3, 9), 8, 1), (rec(7, 20), 20, 1), (rec(2, 5), u64::MAX, 2)] {
        let bytes = wire(KEY, r);
        let result = select(KEY, r.end, [published(&bytes), CLEAR], History { ack: Ack::Unknown, pending: append(start, p) });
        if r.sequence == 0 {
            assert_eq!(result.unwrap().exposure, Exposure::Uncertain(3));
        } else {
            assert_eq!(result.unwrap_err().fault, Fault::Pending);
        }
    }
    let bytes = wire(KEY, rec(2, 4));
    let history = History { ack: Ack::Exact(4), pending: append(4, 1) };
    let slots = [CLEAR, published(&bytes)];
    assert_eq!(select(Key { extent: 95, ..KEY }, 92, slots, history).unwrap_err().fault, Fault::Pending);
    assert_eq!(select(Key { extent: 96, ..KEY }, 92, slots, history).unwrap().exposure, Exposure::Missing(1));
}

#[test]
fn interruption_at_every_transfer_prefix_including_reuse_and_lost_reply() {
    let mut bodies = [wire(KEY, rec(0, 0)), [0; 96]];
    let mut markers = [0xa5, 0];
    let mut retained = rec(0, 0);
    for (turn, p) in [3u32, 1, 2, 3, 2, 1].into_iter().enumerate() {
        let active = turn % 2;
        let target = 1 - active;
        let next = rec(retained.sequence + 1, retained.frames + u64::from(p));
        let body = wire(KEY, next);
        let history = History { ack: Ack::Exact(retained.frames), pending: append(retained.frames, p) };
        let check = |images: &[[u8; 96]; 2], marks: [u8; 2], len, visible| {
            let slots = [0, 1].map(|i| Slot { marker: Some(marks[i]), body: &images[i] });
            let expected = if visible {
                Selected { slot: target, record: next, exposure: Exposure::Whole }
            } else {
                Selected { slot: active, record: retained, exposure: Exposure::Missing(p) }
            };
            for audio_len in [len, u64::MAX] {
                for _ in 0..2 {
                    assert_eq!(select(KEY, audio_len, slots, history), Ok(expected));
                }
            }
        };
        check(&bodies, markers, retained.end, false);
        markers[target] = 0;
        for len in retained.end..=next.end {
            check(&bodies, markers, len, false);
        }
        for prefix in 0..=96 {
            bodies[target][..prefix].copy_from_slice(&body[..prefix]);
            check(&bodies, markers, next.end, false);
        }
        markers[target] = 0xa5;
        check(&bodies, markers, next.end, true);
        retained = next;
    }
}
