use super::*;
/// Exact seek table payload and its absolute location from inspection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table<'a> {
    /// Inspected payload range excluding the block header.
    pub span: crate::Span,
    /// All bytes in that range, including placeholders.
    pub payload: &'a [u8],
}

/// Frame boundary with an absolute byte offset.
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub struct Point {
    /// First sample per channel.
    pub sample: u64,
    /// First byte of frame.
    pub offset: u64,
    /// Samples per channel.
    pub block: u16,
}

/// Available indexing coverage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// No retained points.
    Absent,
    /// All gaps known and within threshold.
    Dense,
    /// Unknown tail or excessive gap.
    Sparse,
}
/// Index coverage and caller-supplied read ceilings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ceiling {
    /// Coverage classification.
    pub class: Class,
    /// Maximum read count.
    pub requests: u64,
    /// Maximum byte count.
    pub bytes: u64,
}
/// Classify even absent indexes, preserving both hard read ceilings.
pub fn classify(index: Option<Index<'_>>, threshold: u64, budget: Budget) -> Ceiling {
    let class = match index {
        Some(i) if !i.points.is_empty() => {
            if i.max_gap().is_some_and(|g| g <= threshold) {
                Class::Dense
            } else {
                Class::Sparse
            }
        }
        _ => Class::Absent,
    };
    Ceiling { class, requests: budget.requests, bytes: budget.bytes }
}

/// Snapshot-bound real points. Only verification can create a prepared index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Index<'a> {
    pub(super) points: &'a [Point],
    pub(super) source: Source,
    pub(super) prepared: Option<Decoder>,
    pub(super) stride: u64,
    pub(super) table_base: u64,
}
impl Index<'_> {
    /// Retained boundaries, in increasing order.
    pub fn points(&self) -> &[Point] {
        self.points
    }
    /// Whether points came from a completed sequential verification.
    pub fn anchored(&self) -> bool {
        self.prepared.is_some()
    }
    /// Largest retained gap in samples, including both ends. None for unknown tail.
    pub fn max_gap(&self) -> Option<u64> {
        let end = self.prepared.map(|d| d.samples).or(self.source.info.total())?;
        let mut prev = 0;
        let mut gap = 0;
        for p in self.points {
            gap = gap.max(p.sample - prev);
            prev = p.sample
        }
        Some(gap.max(end - prev))
    }
    /// Classify the retained points under explicit budgets.
    pub fn classify(&self, threshold: u64, budget: Budget) -> Ceiling {
        classify(Some(*self), threshold, budget)
    }
}

pub(super) fn table_error(base: u64, rule: &'static str, i: usize) -> Fault {
    Fault { declared: Some(i as u64), ..fault(rule, base + (i as u64) * 18, 0) }
}
fn word(b: &[u8]) -> u64 {
    b.iter().fold(0, |n, &x| n << 8 | u64::from(x))
}
pub(super) fn entry(s: Source, base: u64, b: &[u8], i: usize) -> Read<Option<Point>> {
    let sample = word(&b[..8]);
    if sample == u64::MAX {
        return Ok(None);
    }
    let offset = s.audio.checked_add(word(&b[8..16])).filter(|&o| o < s.extent).ok_or(table_error(base, "T.Offset", i))?;
    let block = word(&b[16..]) as u16;
    let end = sample.checked_add(u64::from(block)).ok_or(table_error(base, "T.Target", i))?;
    if block == 0
        || block > s.info.max_block()
        || sample >= 1 << 36
        || (sample == 0) != (offset == s.audio)
        || s.info.total().is_some_and(|n| end > n || (end < n && block < s.info.min_block()))
    {
        return Err(table_error(base, "T.Target", i));
    }
    Ok(Some(Point { sample, offset, block }))
}
pub(super) fn shape(s: Source, table: Table<'_>) -> Read<()> {
    let base = table.span.offset;
    let b = table.payload;
    let len = u64::from(table.span.len);
    if base < 46 || len != b.len() as u64 || base.checked_add(len).is_none_or(|end| end > s.audio) {
        return Err(fault("M.Extent", base, 0));
    }
    if b.len() > 0xffffff || !b.len().is_multiple_of(18) {
        return Err(fault("T.Length", base, 0));
    }
    if b.len() as u64 > s.limits.metadata_bytes {
        return Err(budget(base, Counter::MetadataBytes));
    }
    Ok(())
}
pub(super) fn validate(s: Source, base: u64, b: &[u8]) -> Read<usize> {
    let mut prev: Option<Point> = None;
    let mut real = 0;
    for (i, chunk) in b.as_chunks::<18>().0.iter().enumerate() {
        let Some(p) = entry(s, base, chunk, i)? else {
            continue;
        };
        if real != i {
            return Err(table_error(base, "T.Order", i));
        }
        if let Some(last) = prev {
            if last.sample >= p.sample {
                return Err(table_error(base, "T.Order", i));
            }
            if last.offset >= p.offset {
                return Err(table_error(base, "T.Offset", i));
            }
            if last.block < s.info.min_block() || last.sample + u64::from(last.block) > p.sample {
                return Err(table_error(base, "T.Target", i - 1));
            }
        }
        prev = Some(p);
        real += 1;
    }
    Ok(real)
}

/// Load a caller-supplied exact payload in at most two linear passes, bounded
/// by the metadata byte limit and the 24-bit block length. The first pass
/// checks even discarded points. T.Length denotes an invalid size, T.Order
/// sample or placeholder order, T.Offset byte order or range, and T.Target
/// an impossible or mismatched boundary. Table faults use absolute
/// byte positions and put the original zero-based entry index in declared.
/// A caller may explicitly retry without the index after a table fault.
pub fn load_table<'a>(source: Source, table: Table<'_>, storage: &'a mut [Point]) -> Read<Index<'a>> {
    shape(source, table)?;
    source.check()?;
    let base = table.span.offset;
    let payload = table.payload;
    let real = validate(source, base, payload)?;
    if real > 0 && storage.is_empty() {
        return Err(super::storage());
    }
    let stride = real.div_ceil(storage.len().max(1)).max(1);
    let count = real.div_ceil(stride);
    for (i, dst) in storage[..count].iter_mut().enumerate() {
        let k = i * stride;
        let start = k * 18;
        *dst = entry(source, base, &payload[start..start + 18], k)?.ok_or(table_error(base, "T.Order", k))?;
    }
    Ok(Index { points: &storage[..count], source, prepared: None, stride: stride as u64, table_base: base })
}
