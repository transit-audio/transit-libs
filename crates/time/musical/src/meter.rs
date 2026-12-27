//! Sparse meter on an immutable tempo revision.
//!
//! Pin the grid and matching original tempo values for the entire continuous
//! block. On a revision switch or discontinuity, discard indices and walkers
//! and seek again. The caller manages publication, retirement off the audio
//! thread, scheduling, latency compensation and storage of original intent.
//! Reads borrow the grid without allocation, locking or reference counting.
//!
//! ```
//! use transit_time_musical::{Change, Frame, Limit, Limits, PreparedMap, Stop, Tempo, Tick};
//! use transit_time_musical::meter::{Grid, MeterChange, Signature};
//!
//! let limits = Limits { bytes: Limit::AtMost(65_536), visits: Limit::AtMost(1_000_000) };
//! let map = PreparedMap::prepare(48_000, &[
//!     Change { tick: Tick(0), tempo: Tempo::Hundredths(12_000) },
//! ], limits, Stop::Never).result.unwrap();
//! let grid = Grid::prepare(map, &[MeterChange {
//!     tick: Tick(0), signature: Signature { numerator: 4, denominator: 4 },
//! }], limits, Stop::Never).result.unwrap();
//! let position = grid.containing(Frame(-1)).unwrap();
//! assert_eq!((position.bar, position.beat, position.tick), (0, 4, 959));
//! assert_eq!(grid.tick(position.bar, position.beat, position.tick), Ok(Tick(-1)));
//! assert_eq!(grid.bar_frames(2).unwrap().at_or_after, Frame(96_000));
//! ```

use super::{Failure, Frame, G, LIMIT, Limits, PreparedMap, Projection, Resources, Stop, Tick, Usage, Vec};

/// One beat per denominator note, without accent grouping.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Signature {
    /// Beats per bar, 1 through 64.
    pub numerator: u8,
    /// Power of two from 1 through 64.
    pub denominator: u8,
}

impl Signature {
    fn beat_ticks(self) -> i64 {
        3_840 / i64::from(self.denominator)
    }

    fn bar_ticks(self) -> i64 {
        self.beat_ticks() * i64::from(self.numerator)
    }
}

/// Explicit start, including repetitions of the previous value.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct MeterChange {
    /// Zero for the first row, then strictly increasing bar boundaries.
    pub tick: Tick,
    /// Meter from this tick until the next start. The first also extends backwards.
    pub signature: Signature,
}

/// Decomposition at a whole tick.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Position {
    /// Meter at the chosen tick.
    pub signature: Signature,
    /// Bar 1 starts at zero, preceded by bar 0, then −1 and so on.
    pub bar: i64,
    /// One-based beat.
    pub beat: u8,
    /// Zero-based tick within the beat.
    pub tick: u16,
    /// Mathematical first tick. At the lower edge this can precede the
    /// supported domain. Use [Grid::tick] with beat 1 and tick 0 to check it.
    pub bar_start: Tick,
}

/// Grid construction or lookup failure.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum MeterError {
    /// No signature supplied.
    Empty,
    /// First start differs from zero.
    Origin,
    /// Starts fail to increase strictly.
    Order,
    /// Numerator or denominator outside the accepted set.
    Signature,
    /// Start within a bar. Revalidate the entire corrected input on retry.
    OffBar {
        /// Zero-based input index.
        row: usize,
        /// Supplied start.
        requested: Tick,
        /// Greatest boundary at or before the request under the validated prefix.
        preceding: Tick,
    },
    /// Beat or tick outside the selected bar or beat.
    Component,
    /// End precedes start.
    Reversed,
    /// Unsupported tempo profile for bounded enumeration.
    Profile,
    /// Input, anchor or projection outside the supported domain.
    Range,
    /// Underlying failure including byte or work refusal, cancellation and storage.
    Preparation(Failure),
}

/// Outcome of one attempt, including refusals.
#[derive(Debug)]
pub struct MeterReport {
    /// Complete grid or reason for refusal.
    pub result: Result<Grid, MeterError>,
    /// Additional meter table payload and visits only. Account separately
    /// for the pinned tempo table and input slice, including during preparation.
    pub usage: Usage,
}

#[derive(Debug)]
struct Entry {
    change: MeterChange,
    bar: i64,
    due: Frame,
}

impl Entry {
    fn locate(&self, tick: Tick) -> Position {
        let signature = self.change.signature;
        let offset = tick.0 - self.change.tick.0;
        let length = signature.bar_ticks();
        let within = offset.rem_euclid(length);
        // Both ticks have magnitude at most 2^41. Bars span at least 60
        // ticks from an origin at bar 1, so even the extreme bar numbers
        // fit in i64. Beat is at most 64 and tick within beat at most 3,839.
        Position {
            signature,
            bar: self.bar + offset.div_euclid(length),
            beat: (1 + within / signature.beat_ticks()) as u8,
            tick: (within % signature.beat_ticks()) as u16,
            bar_start: Tick(tick.0 - within),
        }
    }
}

/// Prepared tempo map and meter table owned together.
#[derive(Debug)]
pub struct Grid {
    map: PreparedMap,
    meters: Vec<Entry>,
}

fn checked_tick(tick: Tick) -> Result<Tick, MeterError> {
    if (-2 * LIMIT..=2 * LIMIT).contains(&tick.0) { Ok(tick) } else { Err(MeterError::Range) }
}

impl Grid {
    /// Consume a prepared tempo map off-thread, even on refusal. For m meter
    /// rows and n tempos this takes O(m log(n+1)) work and O(m) extra space.
    /// Each admitted row costs one visit. Poll before reservation and between
    /// rows. The caller bounds cumulative attempts and callback duration.
    pub fn prepare(map: PreparedMap, changes: &[MeterChange], limits: Limits, mut stop: Stop<'_>) -> MeterReport {
        let (result, usage) = Resources::attempt(limits, |resources| {
            if changes.is_empty() {
                return Err(MeterError::Empty);
            }
            // PreparedMap admits only 5..=1,000 BPM. Any widening of its
            // tempo domain requires re-establishing the walk bound here.
            if !(8_000..=768_000).contains(&map.hz) {
                return Err(MeterError::Profile);
            }
            stop.poll().map_err(MeterError::Preparation)?;
            let mut meters: Vec<Entry> = resources.table(changes.len()).map_err(MeterError::Preparation)?;
            for (row, &change) in changes.iter().enumerate() {
                if row != 0 {
                    stop.poll().map_err(MeterError::Preparation)?;
                }
                resources.charge(1, 0).map_err(MeterError::Preparation)?;
                let MeterChange { tick, signature } = change;
                if row == 0 && tick != Tick(0) {
                    return Err(MeterError::Origin);
                }
                if meters.last().is_some_and(|last| tick <= last.change.tick) {
                    return Err(MeterError::Order);
                }
                if !(1..=64).contains(&signature.numerator) || !signature.denominator.is_power_of_two() || signature.denominator > 64 {
                    return Err(MeterError::Signature);
                }
                checked_tick(tick)?;
                let due = map.frame_at(tick).map_err(|_| MeterError::Range)?.at_or_after;
                let bar = if let Some(previous) = meters.last() {
                    let pos = previous.locate(tick);
                    if pos.bar_start != tick {
                        return Err(MeterError::OffBar { row, requested: tick, preceding: pos.bar_start });
                    }
                    pos.bar
                } else {
                    1
                };
                meters.push(Entry { change, bar, due });
            }
            Ok(Self { map, meters })
        });
        MeterReport { result, usage }
    }

    /// Borrow the exact revision for tempo conversions and fractional reporting.
    pub fn tempo(&self) -> &PreparedMap {
        &self.map
    }

    /// Locate a tick in one meter search, including starts at that tick.
    pub fn position(&self, tick: Tick) -> Result<Position, MeterError> {
        checked_tick(tick)?;
        let upper = self.meters.partition_point(|entry| entry.change.tick <= tick);
        Ok(self.meters[upper.saturating_sub(1)].locate(tick))
    }

    /// Locate the floor of the exact inverse in one tempo and one meter search.
    pub fn containing(&self, frame: Frame) -> Result<Position, MeterError> {
        self.position(self.map.tick_at(frame).map_err(|_| MeterError::Range)?.at_or_before)
    }

    /// Locate the nearest whole inverse tick, breaking ties away from zero.
    /// A tick placed at its nearest frame is recovered for in-range conversions
    /// when every segment between exact and placed positions exceeds one frame
    /// per tick (Hz > 16 × BPM). The placement error then spans less than half
    /// a tick. Above 16,000 Hz this covers all tempos. Equality alone is
    /// inconclusive. Slower rates can merge ticks, and arbitrary frames need
    /// not round trip.
    pub fn nearest(&self, frame: Frame) -> Result<Position, MeterError> {
        self.position(self.map.tick_at(frame).map_err(|_| MeterError::Range)?.nearest)
    }

    /// Invert a coordinate without carrying invalid components. Pass (bar, 1,
    /// 0) for a checked anchor. Its quarter position is the tick divided by 960.
    pub fn tick(&self, bar: i64, beat: u8, tick: u16) -> Result<Tick, MeterError> {
        let upper = self.meters.partition_point(|entry| entry.bar <= bar);
        let entry = &self.meters[upper.saturating_sub(1)];
        let signature = entry.change.signature;
        if !(1..=signature.numerator).contains(&beat) || i64::from(tick) >= signature.beat_ticks() {
            return Err(MeterError::Component);
        }
        // The difference of two i64 bars has magnitude below 2^64. Multiplying
        // by at most 245,760 ticks and adding the anchor and offset fits i128.
        let absolute = i128::from(entry.change.tick.0)
            + (i128::from(bar) - i128::from(entry.bar)) * i128::from(signature.bar_ticks())
            + i128::from(beat - 1) * i128::from(signature.beat_ticks())
            + i128::from(tick);
        checked_tick(Tick(i64::try_from(absolute).map_err(|_| MeterError::Range)?))
    }

    /// Project the bar anchor through the full tempo map. Use at_or_after for
    /// eligibility and nearest for placement. Adds one tempo search to inversion.
    pub fn bar_frames(&self, bar: i64) -> Result<Projection<Frame>, MeterError> {
        self.map.frame_at(self.tick(bar, 1, 0)?).map_err(|_| MeterError::Range)
    }

    /// Seed the active indices at start and enumerate explicit changes strictly
    /// inside [start, end). Equal endpoints are valid. Restart at discontinuities.
    /// Two initial searches plus constant work per event and at termination,
    /// with constant auxiliary space.
    pub fn changes(&self, start: Frame, end: Frame) -> Result<(Indices, Changes<'_>), MeterError> {
        if !(-LIMIT..=LIMIT).contains(&start.0) || !(-LIMIT..=LIMIT).contains(&end.0) {
            return Err(MeterError::Range);
        }
        if end < start {
            return Err(MeterError::Reversed);
        }
        let active = Indices {
            tempo: self.map.active_change(start).map_err(|_| MeterError::Range)?,
            meter: self.meters.partition_point(|entry| entry.due <= start).saturating_sub(1),
        };
        Ok((active, Changes { grid: self, active, end }))
    }
}

/// Zero-based source indices valid only for their grid revision.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Indices {
    /// Last eligible tempo, or zero before the origin.
    pub tempo: usize,
    /// Last eligible signature, or zero before the origin.
    pub meter: usize,
}

/// Combined explicit starts at a single eligible frame.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Event {
    /// Absolute first eligible frame.
    pub frame: Frame,
    /// At least one tempo row started.
    pub tempo: bool,
    /// A signature row started.
    pub meter: bool,
    /// State including every start due at this frame.
    pub active: Indices,
}

/// Strictly increasing interior events. Neither origin nor ordinary bars emit.
#[derive(Debug)]
pub struct Changes<'a> {
    grid: &'a Grid,
    active: Indices,
    end: Frame,
}

impl Iterator for Changes<'_> {
    type Item = Event;

    fn next(&mut self) -> Option<Event> {
        let tempos = &self.grid.map.rows;
        let meters = &self.grid.meters;
        let end = i128::from(self.end.0) * G;
        let tempo_due = tempos.get(self.active.tempo + 1).map_or(end, |row| row.due);
        let meter_due = meters.get(self.active.meter + 1).map_or(self.end, |row| row.due);
        // Only positive starts remain. Compute the ceiling without adding
        // G to the scaled coordinate. The end cap keeps conversion in range.
        let due = tempo_due.min(i128::from(meter_due.0) * G).min(end);
        if due <= 0 {
            return None;
        }
        let frame = Frame(((due - 1) / G + 1) as i64);
        if frame >= self.end {
            return None;
        }
        let threshold = i128::from(frame.0) * G;
        let tempo = tempo_due <= threshold;
        let meter = meter_due == frame;
        // At least half a frame per tick and 60 ticks per bar allow at
        // most two tempo starts and one meter start in (frame - 1, frame].
        if tempo {
            self.active.tempo += 1;
            if tempos.get(self.active.tempo + 1).is_some_and(|row| row.due <= threshold) {
                self.active.tempo += 1;
            }
        }
        if meter {
            self.active.meter += 1;
        }
        Some(Event { frame, tempo, meter, active: self.active })
    }
}
