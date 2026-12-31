//! Finite single-owner output history. Never projects through an unpinned map.
use super::{Context, Error, Position, Segment};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Playing {
    pub context: Context,
    pub position: Position,
    pub advance: i128,
    pub part: Option<u64>,
}
impl Playing {
    pub fn shift(self) -> i128 {
        self.position.phase - self.position.address.code
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Stretch {
    activation: Option<u64>,
    pub first: u64,
    pub end: u64,
    pub playing: Option<Playing>,
}
impl Stretch {
    fn at(self, frame: u64) -> Option<Playing> {
        self.playing.map(|p| {
            let mut position = p.position.moved(i128::from(frame - self.first) * p.advance);
            position.active = self.activation.is_some_and(|a| frame >= a);
            Playing { position, ..p }
        })
    }
    fn extends(self, right: Self) -> bool {
        match (self.at(self.end), right.playing) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                a.context == b.context
                    && a.part == b.part
                    && a.advance == b.advance
                    && a.position.lap == b.position.lap
                    && a.shift() == b.shift()
                    && a.position.address.provenance() == b.position.address.provenance()
                    && a.position.address.exact() == b.position.address.exact()
                    && a.position.phase == b.position.phase
            }
            _ => false,
        }
    }
}

#[cfg(test)]
#[test]
fn lap_is_independent_of_affine_continuity() {
    let p = Playing { context: Context::default(), position: Position::default(), advance: 0, part: None };
    let left = Stretch { first: 0, end: 1, playing: Some(p), activation: None };
    let mut right = Stretch { first: 1, end: 2, ..left };
    assert!(left.extends(right));
    right.playing.as_mut().unwrap().position.lap = 1;
    assert!(!left.extends(right));
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    Gone,
    NotYet,
    Stopped { first: u64, end: u64 },
    Played { first: u64, end: u64, value: Playing },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Commit {
    pub entry: Stretch,
    pub evicted: Option<Stretch>,
}

pub struct History<'a> {
    slots: &'a mut [Stretch],
    head: usize,
    count: usize,
    epoch: u64,
    system: u64,
    next: u64,
}
impl<'a> History<'a> {
    pub fn new(slots: &'a mut [Stretch], epoch: u64, system: u64, first: u64) -> Result<Self, Error> {
        if slots.is_empty() {
            return Err(Error::Storage);
        }
        Ok(Self { slots, head: 0, count: 0, epoch, system, next: first })
    }
    pub fn reset(&mut self, epoch: u64, system: u64, first: u64) -> Result<(), Error> {
        if self.epoch == epoch {
            return Err(Error::Identity);
        }
        self.epoch = epoch;
        self.system = system;
        self.next = first;
        self.head = 0;
        self.count = 0;
        Ok(())
    }
    fn slot(&self, index: usize) -> usize {
        let tail = self.slots.len() - self.head;
        if index >= tail { index - tail } else { self.head + index }
    }
    pub fn stopped(&mut self, epoch: u64, system: u64, first: u64, end: u64) -> Result<Commit, Error> {
        self.append(epoch, system, Stretch { first, end, playing: None, activation: None })
    }
    /// Append only an entry of the committed prefix.
    pub fn played(&mut self, epoch: u64, s: Segment, part: Option<u64>, committed_end: u64) -> Result<Commit, Error> {
        if s.end > committed_end {
            return Err(Error::Range);
        }
        let context = s.context();
        let playing = Some(Playing { context, position: s.initial.due, advance: s.step, part });
        self.append(epoch, context.system, Stretch { first: s.first, end: s.end, playing, activation: s.initial.due.active.then_some(s.first) })
    }
    fn append(&mut self, epoch: u64, system: u64, entry: Stretch) -> Result<Commit, Error> {
        if epoch != self.epoch || system != self.system {
            return Err(Error::Identity);
        }
        if entry.first != self.next || entry.end <= entry.first {
            return Err(Error::Order);
        }
        self.next = entry.end;
        if self.count > 0 {
            let slot = self.slot(self.count - 1);
            if self.slots[slot].extends(entry) {
                self.slots[slot].end = entry.end;
                self.slots[slot].activation = self.slots[slot].activation.or(entry.activation);
                return Ok(Commit { entry: self.slots[slot], evicted: None });
            }
        }
        let slot = self.slot(self.count);
        let evicted = if self.count == self.slots.len() {
            self.head = self.slot(1);
            Some(self.slots[slot])
        } else {
            self.count += 1;
            None
        };
        self.slots[slot] = entry;
        Ok(Commit { entry, evicted })
    }
    pub fn lookup(&self, epoch: u64, frame: u64) -> Result<Lookup, Error> {
        if epoch != self.epoch {
            return Err(Error::Identity);
        }
        if frame >= self.next {
            return Ok(Lookup::NotYet);
        }
        let (mut lo, mut hi) = (0, self.count);
        while lo < hi {
            let mid = lo.midpoint(hi);
            if self.slots[self.slot(mid)].first <= frame { lo = mid + 1 } else { hi = mid }
        }
        if lo == 0 {
            return Ok(Lookup::Gone);
        }
        let s = self.slots[self.slot(lo - 1)];
        Ok(match s.at(frame) {
            Some(value) => Lookup::Played { first: s.first, end: s.end, value },
            None => Lookup::Stopped { first: s.first, end: s.end },
        })
    }
}
