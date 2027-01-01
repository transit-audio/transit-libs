use super::*;

/// Strength of the continuous decoding chain, independent of digest status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    /// Local frame and boundary checks only.
    FrameChecked,
    /// Continuous from audio origin or a verified boundary.
    Anchored,
}
/// Path taken to the returned interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// Continued from a committed cursor.
    Forward,
    /// Walked from the audio origin.
    Origin,
    /// Jumped from a loaded metadata point.
    Table,
    /// Used a sequentially verified point.
    Prepared,
    /// Used a midpoint search.
    Bisection,
}
/// Successfully delivered interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landing {
    /// Initial sample per channel.
    pub first: u64,
    /// Delivered samples per channel.
    pub samples: usize,
    /// Chain evidence at delivery.
    pub evidence: Evidence,
    /// Search route.
    pub route: Route,
}

/// Independent position and decoded remainder for one immutable source.
pub struct Cursor<'s> {
    source: Source,
    suffix: &'s mut [i32],
    pos: u64,
    decoder: Decoder,
    evidence: Evidence,
}

#[derive(Clone, Copy)]
enum Phase {
    Start,
    Walk,
    Table(Point, usize),
    Prepared(Point),
    Scan(u64),
    Probe,
    Next(Option<Counter>),
}
#[derive(Clone, Copy)]
struct Candidate {
    decoder: Decoder,
    point: Point,
    phase: Phase,
}

/// Atomic read in progress. Dropping it abandons all staged samples.
pub struct Delivery<'a, 's, 'p> {
    cursor: &'a mut Cursor<'s>,
    output: &'a mut [&'p mut [i32]],
    staging: &'a mut [i32],
    engine: Engine<'a>,
    index: Option<Index<'a>>,
    phase: Phase,
    landing: Landing,
    done: usize,
    goal: u64,
    lo: Decoder,
    hi: u64,
    upper: Option<u64>,
    scan_end: u64,
    resume: u64,
    suffix_start: usize,
    candidate: Option<Candidate>,
    routed: bool,
    no_probes: bool,
}
impl<'s> Cursor<'s> {
    /// Begin at sample zero. Reserve channels times maximum block cells.
    pub fn new(source: Source, suffix: &'s mut [i32]) -> Read<Self> {
        source.check()?;
        if suffix.len() < source.cells()? {
            return Err(storage());
        }
        Ok(Self { source, suffix, pos: 0, decoder: source.decoder(), evidence: Evidence::Anchored })
    }
    /// Next sample per channel.
    pub fn position(&self) -> u64 {
        self.pos
    }
    /// Read with the same delivery contract as [`Self::read`], requiring
    /// [`Evidence::Anchored`] even for an empty interval. A seek requires
    /// a nonempty index from sequential verification. A continuation
    /// inherits the committed evidence and cannot upgrade it with an index.
    /// A foreign index yields S.Changed. Missing evidence yields S.Unanchored
    /// before any request or commit. Neither route uses local search.
    pub fn read_anchored<'a, 'p>(
        &'a mut self,
        target: Option<u64>,
        index: Option<Index<'a>>,
        output: &'a mut [&'p mut [i32]],
        staging: &'a mut [i32],
        workspace: Workspace<'a>,
        budget: Budget,
    ) -> Read<Delivery<'a, 's, 'p>> {
        if index.is_some_and(|i| i.source != self.source) {
            return Err(fault("S.Changed", 0, 0));
        }
        let anchored = match target {
            Some(_) => index.is_some_and(|i| i.anchored() && !i.points.is_empty()),
            None => self.evidence == Evidence::Anchored,
        };
        if !anchored {
            return Err(fault("S.Unanchored", 0, 0));
        }
        let mut delivery = self.read(target, index, output, staging, workspace, budget)?;
        delivery.no_probes = true;
        Ok(delivery)
    }
    /// Start an exact read or seek. None continues from the retained suffix.
    /// B.Unresolved means the target could not be established, including
    /// a request past the end. Retry without an index only by explicit choice.
    pub fn read<'a, 'p>(
        &'a mut self,
        target: Option<u64>,
        index: Option<Index<'a>>,
        output: &'a mut [&'p mut [i32]],
        staging: &'a mut [i32],
        workspace: Workspace<'a>,
        budget: Budget,
    ) -> Read<Delivery<'a, 's, 'p>> {
        let s = self.source;
        let engine = Engine::new(s, workspace, budget)?;
        if index.is_some_and(|i| i.source != s) {
            return Err(fault("S.Changed", 0, 0));
        }
        let samples = output.first().ok_or(storage())?.len();
        if output.len() != s.channels()
            || output.iter().any(|p| p.len() != samples)
            || staging.len() < samples.checked_mul(s.channels()).ok_or(storage())?
        {
            return Err(storage());
        }
        let first = target.unwrap_or(self.pos);
        let goal = first.checked_add(samples as u64).ok_or(unresolved(s.extent))?;
        let forward = target.is_none();
        let lo = if forward { self.decoder } else { s.decoder() };
        let landing = Landing {
            first,
            samples,
            evidence: if forward { self.evidence } else { Evidence::Anchored },
            route: if forward { Route::Forward } else { Route::Origin },
        };
        Ok(Delivery {
            cursor: self,
            output,
            staging,
            engine,
            index,
            phase: Phase::Start,
            landing,
            done: 0,
            goal,
            lo,
            hi: s.extent,
            upper: s.info.total(),
            scan_end: 0,
            resume: 0,
            suffix_start: 0,
            candidate: None,
            routed: forward,
            no_probes: false,
        })
    }
}
impl Delivery<'_, '_, '_> {
    /// Operation charges through the most recent step.
    pub fn cost(&self) -> Cost {
        self.engine.cost
    }
    fn stage(&mut self, old: bool, skip: usize, n: usize) {
        if n == 0 {
            return;
        }
        let s = self.engine.source;
        let data = if old { &*self.cursor.suffix } else { &*self.engine.mem.decoded };
        for i in 0..s.channels() {
            let src = i * s.block() + skip;
            let dst = i * self.landing.samples + self.done;
            self.staging[dst..dst + n].copy_from_slice(&data[src..src + n]);
        }
        self.done += n;
        let c = &mut self.engine.cost;
        c.first_requests.get_or_insert(c.requests);
        c.first_bytes.get_or_insert(c.bytes);
    }
    fn commit(&mut self, old: bool) -> Read<Step<Landing>> {
        let stride = self.engine.source.block();
        let remaining = (self.lo.samples - self.goal) as usize;
        for (i, out) in self.output.iter_mut().enumerate() {
            let start = i * self.landing.samples;
            out.copy_from_slice(&self.staging[start..start + self.landing.samples]);
            let base = i * stride;
            if old {
                self.cursor.suffix.copy_within(base + self.done..base + self.done + remaining, base);
            } else if remaining != 0 {
                let skip = self.suffix_start;
                self.cursor.suffix[base..base + remaining].copy_from_slice(&self.engine.mem.decoded[base + skip..base + skip + remaining]);
            }
        }
        self.cursor.pos = self.goal;
        self.cursor.evidence = self.landing.evidence;
        self.cursor.decoder = self.lo;
        Ok(Step::Done(self.landing))
    }
    fn start(&mut self) -> Read<Step<Landing>> {
        let s = self.engine.source;
        if self.upper.is_some_and(|n| self.goal > n) {
            return Err(unresolved(s.extent));
        }
        if self.landing.route == Route::Forward {
            let n = ((self.lo.samples - self.cursor.pos) as usize).min(self.landing.samples);
            self.stage(true, 0, n);
            if n == self.landing.samples {
                return self.commit(true);
            }
        } else if self.goal == 0 {
            return self.commit(false);
        } else if let Some(d) = self.index.and_then(|i| i.prepared) {
            if self.goal > d.samples {
                return Err(unresolved(s.extent));
            }
            if self.goal == d.samples && self.landing.samples == 0 {
                self.lo = d;
                self.landing.route = Route::Prepared;
                return self.commit(false);
            }
            self.lo.blocking = d.blocking;
            self.lo.nominal = d.nominal;
            self.upper = Some(d.samples);
        }
        self.plan()
    }
    fn plan(&mut self) -> Read<Step<Landing>> {
        let s = self.engine.source;
        if self.lo.offset >= self.hi {
            return Err(unresolved(self.lo.offset));
        }
        if !self.routed && !matches!(self.lo.blocking, Blocking::Unknown | Blocking::Pending) {
            self.routed = true;
            if let Some(index) = self.index {
                let n = index.points.partition_point(|p| p.sample <= self.landing.first);
                if n > 0 {
                    let p = index.points[n - 1];
                    let k = (n - 1) as u64 * index.stride;
                    if p.offset >= self.lo.offset && p.sample >= self.lo.samples {
                        self.phase = if index.anchored() { Phase::Prepared(p) } else { Phase::Table(p, k as usize) };
                        return self.engine.frame_request(p.offset, 0);
                    }
                }
            }
        }
        let f = s.cap();
        if self.routed
            && !self.no_probes
            && self.landing.route != Route::Forward
            && self.landing.route != Route::Prepared
            && self.landing.route != Route::Table
            && self.lo.samples < self.landing.first
            && self.hi - self.lo.offset > f.saturating_mul(4)
        {
            let mid = self.lo.offset + (self.hi - self.lo.offset) / 2;
            self.scan_end = mid + f;
            self.engine.cost.probes += 1;
            self.landing.route = Route::Bisection;
            return self.scan(mid);
        }
        self.phase = Phase::Walk;
        self.engine.frame_request(self.lo.offset, 0)
    }
    fn scan(&mut self, at: u64) -> Read<Step<Landing>> {
        if at > self.scan_end {
            return Err(unresolved(at));
        }
        if self.engine.cost.candidates == self.engine.budget.candidates {
            self.engine.available(at, 0)?;
            return Err(budget(at, Counter::Candidates));
        }
        let n =
            (self.scan_end - at + 1).min(self.engine.source.cap()).min(self.engine.left() / 8).min(self.engine.budget.bytes - self.engine.cost.bytes);
        self.phase = Phase::Scan(at);
        self.engine.request(at, n)
    }
    fn search(&mut self, at: u64, data: &[u8]) -> Read<Step<Landing>> {
        for (i, &b) in data.iter().enumerate() {
            self.engine.cost.work += 8;
            if b == 255 && (i + 1 == data.len() || data[i + 1] & 254 == 248) {
                if i + 1 < data.len() {
                    self.engine.cost.work += 8;
                }
                if self.engine.cost.candidates == self.engine.budget.candidates {
                    return Err(budget(at + i as u64, Counter::Candidates));
                }
                self.engine.cost.candidates += 1;
                let pos = at + i as u64;
                self.resume = pos + 1;
                self.phase = Phase::Probe;
                return self.engine.frame_request(pos, 0);
            }
        }
        self.scan(at + data.len() as u64)
    }
    fn reject(&mut self, phase: Phase, f: Fault) -> Read<Step<Landing>> {
        if matches!(f.rule, "B.Budget" | "B.Storage") {
            return Err(f);
        }
        match phase {
            Phase::Probe => {
                self.engine.cost.rejected += 1;
                self.scan(self.resume)
            }
            Phase::Table(_, i) => Err(index::table_error(self.index.ok_or(unresolved(self.lo.offset))?.table_base, "T.Target", i)),
            _ => Err(f),
        }
    }
    fn frame(&mut self, at: u64, data: &[u8]) -> Read<Step<Landing>> {
        let phase = self.phase;
        let mut d = self.lo;
        d.offset = at;
        let jump = matches!(phase, Phase::Table(..) | Phase::Prepared(_) | Phase::Probe);
        let (p, _) = match self.engine.decode(&mut d, data, jump) {
            Ok(pair) => pair,
            Err(f) if f.rule == "NeedMore" => {
                if matches!(phase, Phase::Probe) && data.len() as u64 >= self.engine.source.cap() {
                    return self.reject(phase, unresolved(at));
                }
                return self.engine.frame_request(at, data.len());
            }
            Err(f) => return self.reject(phase, f),
        };
        if self.hi < d.extent && self.upper.is_some_and(|n| d.samples >= n && d.offset < self.hi) {
            return self.reject(phase, unresolved(at));
        }
        if d.offset > self.hi || (d.offset == self.hi && self.hi < d.extent && self.upper != Some(d.samples)) {
            return self.reject(phase, unresolved(at));
        }
        if jump
            && (self.upper.is_some_and(|n| d.samples > n || (d.samples == n && d.offset != self.hi))
                || p.sample < self.lo.samples
                || (p.offset == self.lo.offset) != (p.sample == self.lo.samples)
                || d.offset == self.hi && self.upper.is_some_and(|n| n != d.samples))
        {
            return self.reject(phase, unresolved(at));
        }
        if let Phase::Table(expected, _) | Phase::Prepared(expected) = phase
            && p != expected
        {
            return self.reject(phase, unresolved(at));
        }
        if let Phase::Walk = phase
            && !self.routed
            && let Some(index) = self.index
        {
            let n = index.points.partition_point(|p| p.sample <= self.landing.first);
            if n > 0 {
                let t = index.points[n - 1];
                if t == p {
                    // The fixed target selects one immutable predecessor.
                    // Retire it even if numbering still needs another frame.
                    // Keep routing pending until the strategy is known.
                    self.index = None;
                    // Walk the gap from this boundary without losing evidence.
                    self.no_probes = true;
                } else if t.sample < d.samples || t.offset < d.offset {
                    return Err(index::table_error(index.table_base, "T.Target", (n - 1) * index.stride as usize));
                }
            }
        }
        let candidate = Candidate { decoder: d, point: p, phase };
        if d.offset == d.extent {
            if let Err(f) = d.finish() {
                return self.reject(phase, f);
            }
        } else if jump || (self.landing.route != Route::Forward && d.samples >= self.goal) {
            self.candidate = Some(candidate);
            // Record the limiting counter before issuance. The response
            // may still contain a complete header, even in a short window.
            let cap = self.engine.available(d.offset, 0)?;
            let reason = if cap >= 16 || cap == d.extent - d.offset {
                None
            } else if cap == self.engine.budget.bytes - self.engine.cost.bytes {
                Some(Counter::Bytes)
            } else if cap == self.engine.left() / 8 {
                Some(Counter::Work)
            } else if cap == self.engine.source.limits.frame_bytes as u64 {
                Some(Counter::FrameBytes)
            } else {
                Some(Counter::FrameWork)
            };
            self.phase = Phase::Next(reason);
            return self.engine.request(d.offset, 16);
        }
        self.accept(candidate)
    }
    fn successor(&mut self, data: &[u8], reason: Option<Counter>) -> Read<Step<Landing>> {
        let candidate = self.candidate.take().ok_or(unresolved(self.lo.offset))?;
        let mut d = candidate.decoder;
        let result = self.engine.header(d, data).and_then(|h| d.observe(&h));
        match result {
            Ok(()) => self.accept(candidate),
            Err(f) if f.rule == "NeedMore" => Err(reason.map_or_else(|| unresolved(f.byte), |counter| budget(f.byte, counter))),
            Err(f) => self.reject(candidate.phase, f),
        }
    }
    fn accept(&mut self, candidate: Candidate) -> Read<Step<Landing>> {
        let Candidate { decoder: d, point: p, phase } = candidate;
        match phase {
            Phase::Table(..) => {
                self.landing.route = Route::Table;
                self.landing.evidence = Evidence::FrameChecked;
            }
            Phase::Prepared(_) => self.landing.route = Route::Prepared,
            Phase::Probe => {
                self.landing.evidence = Evidence::FrameChecked;
                if self.landing.first < p.sample {
                    self.hi = p.offset;
                    self.upper = Some(p.sample);
                    self.engine.cost.discarded = self.engine.cost.discarded.saturating_add(u64::from(p.block));
                    return self.plan();
                }
            }
            _ => (),
        }
        self.lo = d;
        let skip = (self.landing.first.saturating_sub(p.sample)).min(u64::from(p.block)) as usize;
        self.engine.cost.discarded = self.engine.cost.discarded.saturating_add(skip as u64);
        let n = (usize::from(p.block) - skip).min(self.landing.samples - self.done);
        self.stage(false, skip, n);
        if self.done == self.landing.samples && self.goal <= d.samples {
            self.suffix_start = skip + n;
            return self.commit(false);
        }
        if d.offset == d.extent {
            return Err(unresolved(d.offset));
        }
        if d.offset == self.hi {
            if self.upper != Some(d.samples) {
                return Err(unresolved(d.offset));
            }
            self.hi = d.extent;
            self.upper = d.info.total();
        }
        self.plan()
    }
    /// Start with None. Supply full windows at the issued offsets until Done.
    /// A refusal or abandonment preserves the old cursor, suffix and output.
    pub fn step(&mut self, revision: u64, bytes: Option<&[u8]>) -> Read<Step<Landing>> {
        let Some((at, data)) = self.engine.receive(revision, bytes)? else {
            return self.start();
        };
        match self.phase {
            Phase::Start => Err(unresolved(at)),
            Phase::Scan(pos) => self.search(pos, data),
            Phase::Next(reason) => self.successor(data, reason),
            _ => self.frame(at, data),
        }
    }
}
