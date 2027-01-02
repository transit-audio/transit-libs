#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

pub mod source;
mod view;
pub mod wire;
pub use view::{Period, PeriodChoice, Snapshot, Support};

/// Optional step trigger. Fractions are in units of 1/65536.
#[derive(Clone, Copy, Debug)]
pub struct Trigger {
    pub residual_ns: u32,
    pub fraction: u32,
    pub growth: u32,
    pub consistency: u32,
}

/// Explicit, checked comparison profile.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    width: usize,
    minimum_ns: u32,
    trigger: Option<Trigger>,
}

impl Settings {
    pub fn new(intervals: u8, floor_ns: u32, trigger: Option<Trigger>) -> Option<Self> {
        if !(2..=24).contains(&intervals) || !(1..=2_500_000).contains(&floor_ns) {
            return None;
        }
        if let Some(t) = trigger
            && (intervals < 3
                || t.residual_ns > 500_000_000
                || t.fraction.max(t.growth).max(t.consistency) > 65536
                || t.residual_ns | t.fraction == 0)
        {
            return None;
        }
        Some(Self { width: intervals.into(), minimum_ns: floor_ns, trigger })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    ForeignGeneration,
    Exhausted,
    SerialOrder,
    SameGeneration,
}

#[derive(Clone, Copy, Default)]
struct Point {
    i: u64,
    ns: u64,
}

struct Line {
    origin: Point,
    n: i128,
    x: i128,
    y: i128,
    period: Period,
}

impl Line {
    // ADR 0027. At most 25 points. Serial deltas at most 255.
    fn fit(points: &[Point]) -> Self {
        let origin = points[0];
        let (mut x, mut y, mut xx, mut xy) = (0i128, 0i128, 0i128, 0i128);
        for p in points {
            let a = i128::from(p.i - origin.i);
            let b = i128::from(p.ns - origin.ns);
            x += a;
            y += b;
            xx += a * a;
            xy += a * b;
        }
        let n = points.len() as i128;
        Self { origin, n, x, y, period: Period { p: (n * xy - x * y) as u128, q: (n * xx - x * x) as u64 } }
    }

    fn residual(&self, point: Point) -> i128 {
        let x = i128::from(point.i - self.origin.i);
        let y = i128::from(point.ns - self.origin.ns);
        i128::from(self.period.q) * (self.n * y - self.y) - self.period.p as i128 * (self.n * x - self.x)
    }
}

/// A single writer. Supply pulse serials even across known omissions.
pub struct Estimator {
    settings: Settings,
    data: Snapshot,
    points: [Point; 25],
    len: usize,
    last: Option<Point>,
    pending: Option<Point>,
}

impl Estimator {
    pub fn new(generation: u64, settings: Settings) -> Self {
        Self { settings, data: Snapshot::empty(generation, settings.width), points: [Point::default(); 25], len: 0, last: None, pending: None }
    }

    pub fn reset(&mut self, generation: u64) -> Result<(), Refusal> {
        if generation == self.data.generation() {
            return Err(Refusal::SameGeneration);
        }
        *self = Self::new(generation, self.settings);
        Ok(())
    }

    pub fn snapshot(&self) -> Snapshot {
        self.data
    }

    fn clear(&mut self) {
        self.len = 0;
        self.pending = None;
        self.data.clean = 0;
        self.data.current = false;
        self.data.raw = None;
    }

    fn recover(&mut self) {
        self.clear();
        self.data.recovering = true;
    }

    pub fn unknown_loss(&mut self, generation: u64) -> Result<(), Refusal> {
        if generation != self.data.generation() {
            return Err(Refusal::ForeignGeneration);
        }
        self.data.events = Events { unknown_loss: true, ..Events::default() };
        self.recover();
        self.sync();
        Ok(())
    }

    fn sync(&mut self) {
        self.data.points = self.len as u8;
        self.data.span = if self.len == 0 { 0 } else { (self.points[self.len - 1].i - self.points[0].i) as u8 };
        self.data.armed = self.pending.is_some();
    }

    /// A rollback consumes the serial but leaves the arrival watermark unchanged.
    pub fn pulse(&mut self, generation: u64, i: u64, ns: u64) -> Result<(), Refusal> {
        if generation != self.data.generation() {
            return Err(Refusal::ForeignGeneration);
        }
        let mut gap = false;
        if let Some(old) = self.data.serial {
            if old == u64::MAX {
                return Err(Refusal::Exhausted);
            }
            if i <= old {
                return Err(Refusal::SerialOrder);
            }
            gap = i - old > 1;
        }
        self.data.serial = Some(i);
        self.data.events = Events { known_gap: gap, ..Events::default() };
        if let Some(prev) = self.last
            && ns < prev.ns
        {
            self.data.events.rollback = true;
            self.data.rollbacks = self.data.rollbacks.saturating_add(1);
            self.pending = None;
            if self.data.quarantined {
                self.clear()
            }
        } else {
            let point = Point { i, ns };
            self.ingest(point);
            self.last = Some(point);
            self.data.arrival = Some(ns);
        }
        self.sync();
        Ok(())
    }

    fn push(&mut self, point: Point) {
        let mut start = self.len.saturating_sub(self.settings.width);
        while start < self.len && point.i - self.points[start].i > 255 {
            start += 1;
            self.data.events.span_eviction = true;
        }
        if start != 0 {
            self.points.copy_within(start..self.len, 0);
            self.len -= start;
        }
        self.points[self.len] = point;
        self.len += 1;
    }

    fn guard(&mut self, point: Point) {
        self.clear();
        self.data.quarantined = true;
        self.push(point);
    }

    fn ingest(&mut self, point: Point) {
        let mut hole = false;
        if let Some(prev) = self.last {
            let dt = point.ns - prev.ns;
            let h = point.i - prev.i;
            hole = h != 1;
            self.data.events.tied = dt == 0;
            self.data.events.prior_expiry = self.data.lost(point.ns);
            if self.data.timeout(point.ns) {
                self.data.latched = true;
                if !self.data.recovering || dt > 12_000_000_000 || self.data.quarantined {
                    self.recover();
                }
            }
            if hole {
                self.pending = None
            }
            // A fit break preserves the delivery watermark, including across unknown loss.
            if h <= 255 && u128::from(dt) < u128::from(self.settings.minimum_ns) * u128::from(h) {
                self.data.events.short = true;
                self.guard(point);
                return;
            }
        }
        if self.data.quarantined {
            if hole || self.len == 0 { self.clear() } else { self.data.clean += 1 }
        } else if !hole
            && self.len >= 4
            && (self.data.current || self.pending.is_some())
            && let Some(trigger) = self.settings.trigger
        {
            if point.i - self.points[0].i > 255 {
                self.data.events.span_cancelled = self.pending.is_some();
            } else if self.detect(point, trigger) {
                return;
            }
        }
        self.pending = None;
        self.push(point);
        self.data.current = false;
        self.data.raw = None;
        if self.len < 2 || (self.data.quarantined && self.data.clean < 24) {
            return;
        }
        let period = Line::fit(&self.points[..self.len]).period;
        self.data.raw = Some(period);
        if (2_500_000 * u128::from(period.q)..=500_000_000 * u128::from(period.q)).contains(&period.p) {
            self.data.current = true;
            self.data.admission = Some((period, point.ns));
            self.data.latched = false;
            self.data.recovering = false;
            self.data.quarantined = false;
            self.data.clean = 0;
        } else {
            self.data.events.out_of_range = true;
            if self.data.quarantined {
                self.guard(point)
            } else if self.data.recovering {
                self.clear();
                self.push(point)
            }
        }
    }

    // A hit leaves the line frozen until confirmation. No division of timestamps.
    fn detect(&mut self, point: Point, t: Trigger) -> bool {
        let line = Line::fit(&self.points[..self.len]);
        let e = line.residual(point);
        let threshold = line.n as u128 * (65536 * u128::from(line.period.q) * u128::from(t.residual_ns)).max(u128::from(t.fraction) * line.period.p);
        if let Some(first) = self.pending.take() {
            let previous = line.residual(first);
            if e.signum() == previous.signum() && e.unsigned_abs() > previous.unsigned_abs() + ((u128::from(t.growth) * threshold) >> 32) {
                let anchor = self.points[self.len - 1];
                let a = first.ns - anchor.ns;
                let b = point.ns - first.ns;
                if 65536 * u128::from(a.abs_diff(b)) > u128::from(t.consistency) * u128::from(a.min(b)) {
                    self.data.events.inconsistent = true;
                    self.guard(point);
                    return true;
                }
                self.data.events.truncated = true;
                self.clear();
                self.push(anchor);
            }
            self.push(first);
        } else if e.unsigned_abs() * 65536 > threshold {
            self.pending = Some(point);
            self.data.current = false;
            return true;
        }
        false
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Events {
    pub tied: bool,
    pub known_gap: bool,
    pub rollback: bool,
    pub unknown_loss: bool,
    pub prior_expiry: bool,
    pub span_eviction: bool,
    /// A pending step exceeded the prediction span before count eviction.
    pub span_cancelled: bool,
    pub truncated: bool,
    pub out_of_range: bool,
    pub short: bool,
    pub inconsistent: bool,
}

#[cfg(feature = "test-support")]
pub mod checks;
