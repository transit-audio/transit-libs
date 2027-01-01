use super::*;

/// Outcome of checking the optional digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigestStatus {
    /// Digest matched the complete stream.
    Verified,
    /// No digest declared.
    Absent,
}
/// Successful verification of a single immutable revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report<'a> {
    /// Observed samples per channel.
    pub samples: u64,
    /// Observed coded frames.
    pub frames: u64,
    /// Digest evidence.
    pub digest: DigestStatus,
    /// Prepared points from this sequential pass.
    pub index: Index<'a>,
    /// Blocking behavior.
    pub blocking: Blocking,
    /// Whether declared byte bounds were wider than needed.
    pub conservative: bool,
}

/// Sequential count pass. Frame reconstruction stays in temporary storage.
pub struct Count<'a> {
    engine: Engine<'a>,
    decoder: Decoder,
}
/// Start a count pass without digesting or producing output.
pub fn count(source: Source, workspace: Workspace<'_>, budget: Budget) -> Read<Count<'_>> {
    Ok(Count { engine: Engine::new(source, workspace, budget)?, decoder: source.decoder() })
}
impl Count<'_> {
    /// Cumulative operation cost.
    pub fn cost(&self) -> Cost {
        self.engine.cost
    }
    /// Process the last window or start with None.
    pub fn step(&mut self, revision: u64, bytes: Option<&[u8]>) -> Read<Step<u64>> {
        let e = &mut self.engine;
        if let Some((at, data)) = e.receive(revision, bytes)? {
            match e.decode(&mut self.decoder, data, false) {
                Err(f) if f.rule == "NeedMore" => return e.frame_request(at, data.len()),
                result => {
                    result?;
                }
            }
        }
        if self.decoder.offset == e.source.extent {
            self.decoder.finish()?;
            Ok(Step::Done(self.decoder.samples))
        } else {
            e.frame_request(self.decoder.offset, 0)
        }
    }
}

/// Verification in progress. Point storage is temporary until success.
pub struct Verify<'a, 't, 'w> {
    engine: Engine<'w>,
    decoder: Decoder,
    points: Option<&'a mut [Point]>,
    used: usize,
    stride: u64,
    table: &'t [u8],
    table_base: u64,
    next: usize,
    current: Option<Point>,
    digest: Option<AudioDigest>,
    width: SignedWidth,
}

/// Start after validating metadata separately. Supply the entire unthinned
/// table if present. Two traversals of real entries are charged. Use positive
/// stride for nonempty storage. B.Storage signals insufficient space.
/// D.Mismatch means every frame passed but no sample was digest-verified.
pub fn verify<'a, 't, 'w>(
    source: Source,
    table: Option<Table<'t>>,
    storage: &'a mut [Point],
    stride: u64,
    workspace: Workspace<'w>,
    budget: Budget,
) -> Read<Verify<'a, 't, 'w>> {
    if let Some(t) = table {
        index::shape(source, t)?
    }
    let mut engine = Engine::new(source, workspace, budget)?;
    if !storage.is_empty() && stride == 0 {
        return Err(super::storage());
    }
    let width = SignedWidth::new(source.info.bits()).ok_or(super::storage())?;
    let digest = source.info.digest().map(|_| AudioDigest::new());
    if digest.is_some() && engine.mem.packed.len() < width.bytes() * source.channels() {
        return Err(super::storage());
    }
    let table_base = table.map_or(0, |t| t.span.offset);
    let table = table.map_or(&[][..], |t| t.payload);
    let work = table.len() as u64 * 8;
    if work > engine.left() {
        return Err(super::budget(table_base, Counter::Work));
    }
    engine.cost.work = work;
    let n = index::validate(source, table_base, table)?;
    Ok(Verify {
        engine,
        decoder: source.decoder(),
        points: Some(storage),
        used: 0,
        stride: stride.max(1),
        table_base,
        table: &table[..n * 18],
        next: 0,
        current: None,
        digest,
        width,
    })
}
impl<'a> Verify<'a, '_, '_> {
    /// Cumulative operation cost.
    pub fn cost(&self) -> Cost {
        self.engine.cost
    }
    /// Contiguous frames passing the frame checks, even after a digest refusal.
    pub fn frames(&self) -> u64 {
        self.decoder.frames
    }
    /// Contiguous decoded samples per channel.
    pub fn samples(&self) -> u64 {
        self.decoder.samples
    }

    fn point(&mut self, p: Point) -> Read<()> {
        if self.current.is_none() && self.next < self.table.len() / 18 {
            if self.engine.left() < 144 {
                return Err(budget(self.table_base + self.next as u64 * 18, Counter::Work));
            }
            self.engine.cost.work += 144;
            let at = self.next * 18;
            self.current = index::entry(self.engine.source, self.table_base, &self.table[at..at + 18], self.next)?;
        }
        if let Some(t) = self.current {
            if t == p {
                self.next += 1;
                self.current = None
            } else if t.offset < self.decoder.offset || t.sample < self.decoder.samples {
                return Err(index::table_error(self.table_base, "T.Target", self.next));
            }
        }
        if let Some(dst) = self.points.as_deref_mut()
            && !dst.is_empty()
            && (self.decoder.frames - 1).is_multiple_of(self.stride)
        {
            *dst.get_mut(self.used).ok_or(storage())? = p;
            self.used += 1;
        }
        Ok(())
    }
    fn update(&mut self, n: usize) -> Read<()> {
        let Some(digest) = self.digest.as_mut() else {
            return Ok(());
        };
        let s = self.engine.source;
        let mem = &mut self.engine.mem;
        let mut planes: [&[i32]; 8] = [&[]; 8];
        for (plane, chunk) in planes.iter_mut().zip(mem.decoded.chunks_exact(s.block())) {
            *plane = &chunk[..n];
        }
        let unit = self.width.bytes() * s.channels();
        let capacity = mem.packed.len() / unit;
        let mut start = 0;
        while start < n {
            let take = capacity.min(n - start);
            let out = &mut mem.packed[..take * unit];
            self.width.pack_le(&planes[..s.channels()], start, out).map_err(|_| storage())?;
            digest.update(out);
            start += take;
        }
        Ok(())
    }
    /// Start with None. On success the returned index borrows the point storage.
    pub fn step(&mut self, revision: u64, bytes: Option<&[u8]>) -> Read<Step<Report<'a>>> {
        if let Some((at, data)) = self.engine.receive(revision, bytes)? {
            match self.engine.decode(&mut self.decoder, data, false) {
                Err(f) if f.rule == "NeedMore" => return self.engine.frame_request(at, data.len()),
                result => {
                    let (p, frame) = result?;
                    self.point(p)?;
                    self.update(frame.samples)?;
                }
            }
        }
        let d = self.decoder;
        if d.offset != d.extent {
            return self.engine.frame_request(d.offset, 0);
        }
        d.finish()?;
        if self.next != self.table.len() / 18 {
            return Err(index::table_error(self.table_base, "T.Target", self.next));
        }
        let digest = match self.digest.take() {
            Some(hash) => {
                if Some(hash.finish()) != d.info.digest() {
                    return Err(fault("D.Mismatch", 26, 0));
                }
                DigestStatus::Verified
            }
            None => DigestStatus::Absent,
        };
        let points = self.points.take().ok_or(storage())?;
        let index =
            Index { points: &points[..self.used], table_base: self.table_base, source: self.engine.source, prepared: Some(d), stride: self.stride };
        Ok(Step::Done(Report { samples: d.samples, frames: d.frames, digest, index, blocking: d.blocking, conservative: d.bounds_conservative() }))
    }
}
