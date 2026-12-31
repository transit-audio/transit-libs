#![no_std]
#![forbid(unsafe_code)]
#![doc=include_str!("../README.md")]

pub mod events;
pub mod grid;
pub mod history;

pub const G: i128 = 1 << 70;
const LIMIT: i128 = G << 41;
fn valid(c: i128) -> bool {
    (-LIMIT..=LIMIT).contains(&c)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Range,
    OffGrid,
    Identity,
    Cycle,
    Cut,
    Frames,
    Cuts,
    Segments,
    Visits,
    Searches,
    Probes,
    Outputs,
    Order,
    Storage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Context {
    pub run: u64,
    pub revision: u64,
    pub system: u64,
    pub cycle_revision: u64,
}

/// Ordered by the ceiling code, then off-grid sample before exact grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Anchor {
    code: i128,
    sample: Option<i64>,
    off_grid: bool,
}
impl Anchor {
    pub fn tick_code(code: i128) -> Result<Self, Error> {
        if !valid(code) {
            return Err(Error::Range);
        }
        Ok(Self::grid(code))
    }
    /// Supply the checked threshold and equality bit from the pinned revision.
    pub fn sample(sample: i64, code: i128, exact: bool) -> Result<Self, Error> {
        if sample.unsigned_abs() > 1 << 40 || !valid(code) || (!exact && code == -LIMIT) {
            return Err(Error::Range);
        }
        Ok(Self { code, sample: Some(sample), off_grid: !exact })
    }
    pub fn code(self) -> i128 {
        self.code
    }
    pub fn provenance(self) -> Option<i64> {
        self.sample
    }
    pub fn exact(self) -> bool {
        !self.off_grid
    }
    fn grid(code: i128) -> Self {
        Self { code, sample: None, off_grid: false }
    }
    fn key(self) -> (i128, bool) {
        (self.code, !self.off_grid)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cycle {
    pub start: Anchor,
    pub end: Anchor,
}
impl Cycle {
    fn width(self) -> Result<i128, Error> {
        let d = self.end.code - self.start.code;
        if d <= 0 {
            return Err(Error::Cycle);
        }
        Ok(d)
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Cut {
    pub frame: u64,
    pub rate: Option<i128>,
    pub bound: Option<Option<i128>>,
    pub label: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Position {
    pub phase: i128,
    pub address: Anchor,
    pub lap: u64,
    pub active: bool,
}
impl Position {
    fn moved(self, d: i128) -> Self {
        Self { phase: self.phase + d, address: if d == 0 { self.address } else { Anchor::grid(self.address.code + d) }, ..self }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    initialized: bool,
    context: Context,
    cycle: Option<Cycle>,
    frame: u64,
    previous: Option<Position>,
    due: Position,
    rate: i128,
    bound: Option<i128>,
    incoming: i128,
    arrival: bool,
    wrap: bool,
}
impl Cursor {
    pub fn frame(self) -> u64 {
        self.frame
    }
    pub fn last_rendered(self) -> Option<Position> {
        self.previous
    }
    pub fn next_due(self) -> Position {
        self.due
    }
    pub fn pending_wrap(self) -> bool {
        self.wrap
    }
    pub fn pending_bound(self) -> bool {
        self.arrival
    }

    fn successor(&mut self, p: Position, d: i128) -> Result<(), Error> {
        let mut next = p.moved(d);
        if !valid(next.phase) {
            return Err(Error::Range);
        }
        self.wrap = false;
        if let Some(c) = self.cycle {
            let width = c.width()?;
            if !p.active && next.address.key() >= c.start.key() {
                if next.address.key() >= c.end.key() {
                    return Err(Error::Cycle);
                }
                next.active = true;
            } else if p.active {
                if d > width {
                    return Err(Error::Cycle);
                }
                if next.address.key() >= c.end.key() {
                    self.wrap = true;
                    next.address = Anchor::grid(next.address.code - width);
                    if next.address.key() >= c.end.key() {
                        return Err(Error::Cycle);
                    }
                    next.lap = p.lap.checked_add(1).ok_or(Error::Range)?;
                }
            }
        }
        if !valid(next.address.code) {
            return Err(Error::Range);
        }
        self.previous = Some(p);
        self.due = next;
        self.incoming = d;
        self.arrival = d > 0 && self.bound == Some(next.phase);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Entry {
    Fresh { anchor: Anchor, rate: i128, bound: Option<i128> },
    Continue(Cursor),
    ChangeCycle(Cursor),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Segment {
    first: u64,
    end: u64,
    initial: Cursor,
    step: i128,
    labels: (u32, u32),
    installed_here: bool,
}
impl Segment {
    pub fn first(&self) -> u64 {
        self.first
    }
    pub fn end(&self) -> u64 {
        self.end
    }
    pub fn context(&self) -> Context {
        self.initial.context
    }
    pub fn advance(&self) -> i128 {
        self.step
    }
    pub fn configured(&self) -> i128 {
        self.initial.rate
    }
    pub fn bound(&self) -> Option<i128> {
        self.initial.bound
    }
    pub fn labels(&self) -> core::ops::Range<usize> {
        self.labels.0 as usize..self.labels.1 as usize
    }
    /// Incoming bound arrival precedes any installed-at-current bound.
    pub fn arrivals(&self) -> (bool, bool) {
        (self.initial.arrival, self.installed_here)
    }
    pub fn position(&self, frame: u64) -> Option<Position> {
        (self.first..self.end).contains(&frame).then(|| self.at(frame))
    }
    fn at(&self, f: u64) -> Position {
        self.initial.due.moved(i128::from(f - self.first) * self.step)
    }
    fn after(&self, end: u64) -> Result<Cursor, Error> {
        let mut cur = self.initial;
        cur.frame = end;
        cur.successor(self.at(end - 1), self.step)?;
        Ok(cur)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub context: Context,
    pub cycle: Option<Cycle>,
    pub first: u64,
    pub frames: u32,
    pub entry: Entry,
    pub cuts: &'a [Cut],
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub frames: u32,
    pub cuts: u32,
    pub segments: u32,
}

pub struct Mapped<'a> {
    start: Cursor,
    cursor: Cursor,
    data: &'a [Segment],
    pub cost: Cost,
    pub failure: Option<Error>,
}
impl<'a> Mapped<'a> {
    pub fn cursor(&self) -> Cursor {
        self.cursor
    }
    pub fn segments(&self) -> &'a [Segment] {
        self.data
    }
    pub fn first(&self) -> u64 {
        self.start.frame
    }
    /// Return the exact continuation after committing [first,end).
    pub fn prefix(&self, end: u64) -> Result<Cursor, Error> {
        if !(self.first()..=self.cursor.frame).contains(&end) {
            return Err(Error::Range);
        }
        if end == self.first() {
            return Ok(self.start);
        }
        let j = self.data.partition_point(|s| s.end < end);
        self.data[j].after(end)
    }
    /// Visit committed stretches only. Last entry is clipped at end.
    pub fn prefix_segments(&self, end: u64) -> Result<impl Iterator<Item = Segment> + '_, Error> {
        self.prefix(end)?;
        Ok(self.data.iter().take_while(move |s| s.first < end).map(move |s| Segment { end: s.end.min(end), ..*s }))
    }
}

fn setup(req: &Request<'_>) -> Result<Cursor, Error> {
    let Request { context, first, cycle, entry, .. } = *req;
    if let Some(c) = cycle {
        c.width()?;
    }
    match entry {
        Entry::Fresh { anchor, rate, bound } => {
            if !(0..=4 * G).contains(&rate) || bound.is_some_and(|b| !valid(b) || b < anchor.code) {
                return Err(Error::Range);
            }
            if cycle.is_some_and(|c| anchor.key() >= c.end.key()) {
                return Err(Error::Cycle);
            }
            let active = cycle.is_some_and(|c| anchor.key() >= c.start.key());
            let due = Position { phase: anchor.code, address: anchor, lap: 0, active };
            Ok(Cursor { initialized: true, context, cycle, frame: first, due, rate, bound, arrival: bound == Some(anchor.code), ..Cursor::default() })
        }
        Entry::Continue(cur) => {
            if !cur.initialized || cur.frame != first || cur.context != context || cur.cycle != cycle {
                return Err(Error::Identity);
            }
            Ok(cur)
        }
        Entry::ChangeCycle(mut cur) => {
            let mut p = cur.previous.ok_or(Error::Identity)?;
            if cur.frame != first
                || cur.context.cycle_revision == context.cycle_revision
                || (Context { cycle_revision: context.cycle_revision, ..cur.context }) != context
            {
                return Err(Error::Identity);
            }
            if cycle.is_some_and(|c| p.address.key() >= c.end.key()) {
                return Err(Error::Cycle);
            }
            p.active = cycle.is_some_and(|c| p.address.key() >= c.start.key());
            p.lap = 0;
            cur.context = context;
            cur.cycle = cycle;
            cur.successor(p, cur.incoming)?;
            Ok(cur)
        }
    }
}

fn pay(used: &mut u32, limit: u32, error: Error) -> Result<(), Error> {
    if *used >= limit {
        return Err(error);
    }
    *used += 1;
    Ok(())
}

/// Failing frame and later storage are scratch. Commit only the shared
/// successful prefix across this map and all its readers.
pub fn map<'a>(req: Request<'_>, limits: Cost, out: &'a mut [Segment]) -> Result<Mapped<'a>, Error> {
    let end = req.first.checked_add(u64::from(req.frames)).ok_or(Error::Range)?;
    if req.cuts.len() > u32::MAX as usize || (req.frames == 0 && !req.cuts.is_empty()) {
        return Err(Error::Cut);
    }
    let start = setup(&req)?;
    let mut cur = start;
    let mut cost = Cost::default();
    let mut n = 0usize;
    let result = (|| {
        while cur.frame < end {
            pay(&mut cost.frames, limits.frames, Error::Frames)?;
            let mut before = cur;
            let f = cur.frame;
            let a = cost.cuts;
            while let Some(cut) = req.cuts.get(cost.cuts as usize) {
                if cut.frame < f || cut.frame >= end {
                    return Err(Error::Cut);
                }
                if cut.frame > f {
                    break;
                }
                pay(&mut cost.cuts, limits.cuts, Error::Cuts)?;
            }
            let mut rate = false;
            let mut bound = false;
            for cut in &req.cuts[a as usize..cost.cuts as usize] {
                if let Some(v) = cut.rate {
                    if rate {
                        return Err(Error::Cut);
                    }
                    rate = true;
                    before.rate = v;
                }
                if let Some(v) = cut.bound {
                    if bound {
                        return Err(Error::Cut);
                    }
                    bound = true;
                    before.bound = v;
                }
            }
            let p = before.due;
            if !(0..=4 * G).contains(&before.rate) || before.bound.is_some_and(|b| !valid(b) || b < p.phase) {
                return Err(Error::Range);
            }
            let d = before.bound.map_or(before.rate, |b| before.rate.min(b - p.phase));
            let mut next = before;
            next.successor(p, d)?;
            next.frame = f + 1;
            if n == 0
                || a != cost.cuts
                || before.wrap
                || before.arrival
                || before.previous.is_some_and(|v| v.active != p.active)
                || out[n - 1].step != d
            {
                if n == out.len() {
                    return Err(Error::Segments);
                }
                pay(&mut cost.segments, limits.segments, Error::Segments)?;
                out[n] = Segment {
                    first: f,
                    end: f + 1,
                    initial: before,
                    step: d,
                    labels: (a, cost.cuts),
                    installed_here: bound && before.bound == Some(p.phase),
                };
                n += 1;
            } else {
                out[n - 1].end = f + 1
            }
            cur = next;
        }
        Ok(())
    })();
    Ok(Mapped { start, cursor: cur, data: &out[..n], cost, failure: result.err() })
}
