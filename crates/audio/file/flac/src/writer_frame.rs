//! Bounded frame search. Keep one signal and its partition tree frontier
//! live at a time. Only the winning parameter vectors survive the search.
use super::{B, Effort, Format, WriteSpace};

pub(super) fn signals(f: Format) -> usize {
    if f.channels == 2 && f.effort == Effort::Balanced { 4 } else { usize::from(f.channels) }
}

fn leaves(f: Format) -> usize {
    if f.effort == Effort::Balanced { 256 } else { 1 }
}

pub(super) fn scratch_len(f: Format) -> usize {
    B + leaves(f) * (31 + signals(f))
}

pub(super) fn rate(hz: u32) -> u8 {
    let table = [88200, 176400, 192000, 8000, 16000, 22050, 24000, 32000, 44100, 48000, 96000];
    if let Some(i) = table.iter().position(|&v| v == hz) {
        1 + i as u8
    } else if hz.is_multiple_of(1000) && hz <= 255000 {
        12
    } else if hz <= 65535 {
        13
    } else if hz.is_multiple_of(10) && hz <= 655350 {
        14
    } else {
        0
    }
}

fn block(n: usize) -> u8 {
    match n {
        192 => 1,
        576 => 2,
        1152 => 3,
        2304 => 4,
        256..=4096 if n.is_power_of_two() => n.trailing_zeros() as u8,
        1..=255 => 6,
        _ => 7,
    }
}

// The frame span is zeroed once so a unary run costs one cursor advance.
struct Bits<'a> {
    bytes: &'a mut [u8],
    pos: usize,
}

impl Bits<'_> {
    fn put(&mut self, n: usize, value: u64) {
        let mut left = n;
        while left != 0 {
            let space = 8 - self.pos % 8;
            let take = left.min(space);
            left -= take;
            self.bytes[self.pos / 8] |= (((value >> left) & ((1 << take) - 1)) as u8) << (space - take);
            self.pos += take;
        }
    }

    fn header(&mut self, f: Format, n: usize, ordinal: u64, assignment: u8) {
        let b = block(n);
        let r = rate(f.rate);
        let d = match f.bits {
            16 => 4,
            20 => 5,
            24 => 6,
            _ => 7,
        };
        self.put(16, 0xfff8);
        self.put(4, b.into());
        self.put(4, r.into());
        self.put(4, assignment.into());
        self.put(4, d * 2);
        let len = match ordinal {
            0..=127 => 1,
            128..=2047 => 2,
            2048..=65535 => 3,
            65536..=2097151 => 4,
            _ => 5,
        };
        if len == 1 {
            self.put(8, ordinal)
        } else {
            self.put(8, (255u64 << (8 - len)) | (ordinal >> (6 * (len - 1))));
            for i in (0..len - 1).rev() {
                self.put(8, 128 | ((ordinal >> (6 * i)) & 63))
            }
        }
        match b {
            6 => self.put(8, n as u64 - 1),
            7 => self.put(16, n as u64 - 1),
            _ => {}
        }
        match r {
            12 => self.put(8, u64::from(f.rate / 1000)),
            13 => self.put(16, f.rate.into()),
            14 => self.put(16, u64::from(f.rate / 10)),
            _ => {}
        }
        let mut crc = 0u8;
        for &byte in &self.bytes[..self.pos / 8] {
            crc ^= byte;
            for _ in 0..8 {
                crc = (crc << 1) ^ if crc & 128 != 0 { 7 } else { 0 }
            }
        }
        self.put(8, crc.into());
    }

    fn finish(mut self) -> usize {
        let len = self.pos.div_ceil(8);
        let mut crc = 0u16;
        for &byte in &self.bytes[..len] {
            crc ^= u16::from(byte) << 8;
            for _ in 0..8 {
                crc = (crc << 1) ^ if crc & 0x8000 != 0 { 0x8005 } else { 0 }
            }
        }
        self.pos = len * 8;
        self.put(16, crc.into());
        len + 2
    }

    fn subframe(&mut self, plan: Plan, x: &mut [i64], ks: &[i64]) {
        self.put(8, u64::from(plan.kind) * 2);
        let warm = match plan.kind {
            0 => 1,
            1 => x.len(),
            v => usize::from(v - 8),
        };
        for &sample in &x[..warm] {
            self.put(plan.width, sample as u64)
        }
        if plan.kind < 8 {
            return;
        }
        self.put(2, plan.method.into());
        self.put(4, plan.p.into());
        for order in 1..=warm {
            difference(x, order)
        }
        for (i, (partition, &k)) in x.chunks_exact(x.len() >> plan.p).zip(ks).enumerate() {
            self.put(4 + usize::from(plan.method), k as u64);
            let start = if i == 0 { warm } else { 0 };
            for &v in &partition[start..] {
                let u = fold(v);
                self.pos += (u >> k) as usize;
                self.put(1, 1);
                self.put(k as usize, u as u64);
            }
        }
    }
}

// Ordering of these fields encodes all ties except k, resolved per row.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Plan {
    bits: i64,
    kind: u8,
    method: u8,
    p: u8,
    width: usize,
}

fn difference(x: &mut [i64], order: usize) {
    for i in (order..x.len()).rev() {
        x[i] -= x[i - 1]
    }
}

fn fold(v: i64) -> i64 {
    (v << 1) ^ (v >> 63)
}

fn signal(f: Format, id: usize, pending: &[i32], x: &mut [i64]) -> usize {
    let c = usize::from(f.channels);
    for (i, s) in x.iter_mut().enumerate() {
        *s = if id < c {
            i64::from(pending[id * B + i])
        } else {
            let left = i64::from(pending[i]);
            let right = i64::from(pending[B + i]);
            if id == 2 { left - right } else { (left + right) >> 1 }
        };
    }
    usize::from(f.bits) + usize::from(c == 2 && id == 2)
}

// At a leaf, accumulate exact unary quotients once, shared by both
// methods. Upper bound per column is 4096 * (2^32 - 2). The remaining
// Rice costs are affine in the partition's residual count.
fn accumulate(sums: &mut [i64], x: &[i64], order: usize, p: u8) {
    sums.fill(0);
    for (i, (part, row)) in x.chunks_exact(x.len() >> p).zip(sums.as_chunks_mut::<31>().0.iter_mut()).enumerate() {
        let start = if i == 0 { order } else { 0 };
        for &sample in &part[start..] {
            let u = fold(sample);
            for (k, column) in row.iter_mut().enumerate() {
                *column += u >> k
            }
        }
    }
}

fn reduce(sums: &mut [i64]) {
    for i in 0..sums.len() / 62 {
        for k in 0..31 {
            sums[i * 31 + k] = sums[i * 62 + k] + sums[i * 62 + 31 + k];
        }
    }
}

fn cheapest(row: &[i64], n: i64, method: u8) -> (i64, i64) {
    let mut best = (i64::MAX, 0);
    let limit = if method == 0 { 15 } else { 31 };
    for (k, &q) in row[..limit].iter().enumerate() {
        let k = k as i64;
        best = best.min((q + n * (1 + k), k));
    }
    best
}

fn search(x: &mut [i64], width: usize, sums: &mut [i64], ks: &mut [i64]) -> Plan {
    let n = x.len();
    let constant = x.iter().all(|&s| s == x[0]);
    let mut best = Plan { bits: 8 + if constant { width as i64 } else { (width * n) as i64 }, kind: u8::from(!constant), width, ..Plan::default() };
    let max_order = if ks.len() == 1 { 2 } else { 4 };
    for order in 0..=max_order.min(n - 1) {
        if order != 0 {
            difference(x, order)
        }
        // Even 33-bit side data after four differences fits comfortably in
        // i64. A rejected order need not invalidate a higher difference.
        if x[order..].iter().any(|v| v.abs() > i64::from(i32::MAX)) {
            continue;
        }
        let mut top = (n.trailing_zeros().min(ks.len().ilog2())) as u8;
        while n >> top <= order {
            top -= 1
        }
        accumulate(&mut sums[..31 << top], x, order, top);
        for p in (0..=top).rev() {
            let rows = &mut sums[..31 << p];
            let count = |i: usize| ((n >> p) - if i == 0 { order } else { 0 }) as i64;
            for method in 0..=1u8 {
                let mut bits = 14 + (order * width) as i64;
                for (i, row) in rows.as_chunks::<31>().0.iter().enumerate() {
                    bits += 4 + i64::from(method) + cheapest(row, count(i), method).0;
                }
                let candidate = Plan { bits, kind: 8 + order as u8, method, p, width };
                if candidate < best {
                    best = candidate;
                    for (i, row) in rows.as_chunks::<31>().0.iter().enumerate() {
                        ks[i] = cheapest(row, count(i), method).1
                    }
                }
            }
            if p != 0 {
                reduce(rows)
            }
        }
    }
    best
}

fn assignment(f: Format, plans: &[Plan; 8]) -> (u8, [usize; 8]) {
    let mut ids = [0, 1, 2, 3, 4, 5, 6, 7];
    if f.channels != 2 || f.effort == Effort::Fast {
        return (f.channels - 1, ids);
    }
    // All header, checksum and footer sizes are identical across these
    // assignments, so only the byte-rounded subframe sum varies.
    let mut best = (i64::MAX, 0, 0, 0);
    for (code, a, b) in [(1, 0, 1), (8, 0, 2), (9, 2, 1), (10, 3, 2)] {
        best = best.min(((plans[a].bits + plans[b].bits + 7) / 8, code, a, b));
    }
    ids[0] = best.2;
    ids[1] = best.3;
    (best.1, ids)
}

pub(super) fn encode(f: Format, space: &mut WriteSpace<'_>, ordinal: u64, n: usize) -> usize {
    let (storage, rest) = space.scratch.split_at_mut(B);
    let x = &mut storage[..n];
    let (sums, params) = rest.split_at_mut(31 * leaves(f));
    let mut plans = [Plan::default(); 8];
    for (i, plan) in plans.iter_mut().enumerate().take(signals(f)) {
        let width = signal(f, i, space.pending, x);
        *plan = search(x, width, sums, &mut params[i * leaves(f)..(i + 1) * leaves(f)]);
    }
    let (code, ids) = assignment(f, &plans);
    // Every winner is at most independent verbatim after rounding.
    // Header length <= 14 bytes; footer length is two.
    let bytes = &mut space.encoded[..super::bound(f, n as u64) as usize];
    bytes.fill(0);
    let mut stream = Bits { bytes, pos: 0 };
    stream.header(f, n, ordinal, code);
    for &id in &ids[..usize::from(f.channels)] {
        signal(f, id, space.pending, x);
        stream.subframe(plans[id], x, &params[id * leaves(f)..]);
    }
    stream.finish()
}
