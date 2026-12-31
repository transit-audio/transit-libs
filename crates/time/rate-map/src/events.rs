//! Off-thread index checks and bounded occurrence enumeration.
use super::{Anchor, Context, Cycle, Error, Mapped, Segment, pay};

#[derive(Clone, Copy, Debug)]
pub struct Interval {
    pub lower: Anchor,
    pub upper: Anchor,
    pub include_lower: bool,
    pub include_upper: bool,
    pub lap: u64,
    pub filtered: bool,
}
impl Segment {
    /// Ordered ownership of the first frame. Interior frames use (previous,current].
    pub fn intervals(&self) -> [Option<Interval>; 2] {
        let c = self.initial;
        let p = c.due;
        let mut i = Interval { lower: p.address, upper: p.address, include_lower: true, include_upper: true, lap: p.lap, filtered: p.active };
        let Some(old) = c.previous else { return [Some(i), None] };
        if c.wrap
            && let Some(cycle) = c.cycle
        {
            let tail = Interval { lower: old.address, upper: cycle.end, include_lower: false, include_upper: false, lap: old.lap, filtered: true };
            i.lower = cycle.start;
            return [Some(tail), Some(i)];
        }
        if c.incoming == 0 {
            return [None, None];
        }
        i.lower = old.address;
        i.include_lower = false;
        i.filtered = old.active;
        [Some(i), None]
    }
}

pub struct Index<'a> {
    revision: u64,
    system: u64,
    cycle_revision: u64,
    cycle: Option<Cycle>,
    keys: &'a [Anchor],
    eligible: &'a [Anchor],
    start: usize,
}
impl<'a> Index<'a> {
    /// Keys in exact order, stable on ties. Each result indexes this slice.
    pub fn prepare(context: Context, cycle: Option<Cycle>, keys: &'a [Anchor]) -> Result<Self, Error> {
        if keys.len() > u32::MAX as usize {
            return Err(Error::Storage);
        }
        if keys.windows(2).any(|w| w[0].key() > w[1].key()) {
            return Err(Error::Order);
        }
        let (start, end) = if let Some(c) = cycle {
            c.width()?;
            (keys.partition_point(|k| k.key() < c.start.key()), keys.partition_point(|k| k.key() < c.end.key()))
        } else {
            (0, keys.len())
        };
        Ok(Self {
            revision: context.revision,
            system: context.system,
            cycle_revision: context.cycle_revision,
            cycle,
            keys,
            eligible: &keys[start..end],
            start,
        })
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Occurrence {
    pub frame: u64,
    pub lap: u64,
    pub index: u32,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Budget {
    pub visits: u32,
    pub searches: u32,
    pub probes: u32,
    pub outputs: u32,
}
pub struct Matches<'a> {
    pub items: &'a [Occurrence],
    pub end: u64,
    pub charges: Budget,
    pub failure: Option<Error>,
}
impl Matches<'_> {
    pub fn before(&self, end: u64) -> Result<&[Occurrence], Error> {
        if end > self.end {
            return Err(Error::Range);
        }
        Ok(&self.items[..self.items.partition_point(|o| o.frame < end)])
    }
}

pub fn enumerate<'a>(mapped: &Mapped<'_>, end: u64, index: &Index<'_>, budget: Budget, out: &'a mut [Occurrence]) -> Result<Matches<'a>, Error> {
    let context = mapped.start.context;
    if context.revision != index.revision
        || context.system != index.system
        || context.cycle_revision != index.cycle_revision
        || mapped.start.cycle != index.cycle
    {
        return Err(Error::Identity);
    }
    let segments = mapped.prefix_segments(end)?;
    let mut charges = Budget::default();
    let mut unserved = mapped.first();
    let result = (|| {
        for segment in segments {
            unserved = segment.first;
            pay(&mut charges.visits, budget.visits, Error::Visits)?;
            let [a, b] = segment.intervals();
            let p = segment.initial.due;
            let interior = (segment.end - segment.first > 1 && segment.step > 0).then(|| Interval {
                lower: p.address,
                upper: segment.at(segment.end - 1).address,
                include_lower: false,
                include_upper: true,
                lap: p.lap,
                filtered: p.active,
            });
            for (part, piece) in [a, b, interior].into_iter().enumerate() {
                let Some(piece) = piece else { continue };
                unserved = segment.first + u64::from(part == 2);
                pay(&mut charges.searches, budget.searches, Error::Searches)?;
                let (keys, offset) = if piece.filtered { (index.eligible, index.start) } else { (index.keys, 0) };
                let (mut lo, mut hi) = (0, keys.len());
                while lo < hi {
                    pay(&mut charges.probes, budget.probes, Error::Probes)?;
                    let mid = lo.midpoint(hi);
                    let k = keys[mid].key();
                    if k < piece.lower.key() || (!piece.include_lower && k == piece.lower.key()) { lo = mid + 1 } else { hi = mid }
                }
                while lo < keys.len() {
                    pay(&mut charges.probes, budget.probes, Error::Probes)?;
                    let key = keys[lo];
                    if key.key() > piece.upper.key() || (!piece.include_upper && key.key() == piece.upper.key()) {
                        break;
                    }
                    let delta = key.code - p.address.code;
                    let frame = if part == 2 { segment.first + ((delta + segment.step - 1) / segment.step).max(1) as u64 } else { segment.first };
                    unserved = frame;
                    if charges.outputs as usize == out.len() {
                        return Err(Error::Outputs);
                    }
                    pay(&mut charges.outputs, budget.outputs, Error::Outputs)?;
                    out[charges.outputs as usize - 1] = Occurrence { frame, lap: piece.lap, index: (offset + lo) as u32 };
                    lo += 1;
                }
            }
        }
        unserved = end;
        Ok(())
    })();
    let written = &out[..charges.outputs as usize];
    let keep = written.partition_point(|o| o.frame < unserved);
    Ok(Matches { items: &written[..keep], end: unserved, charges, failure: result.err() })
}
