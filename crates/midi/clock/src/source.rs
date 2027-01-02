//! Ordered source observations. The caller owns transport and stored position.
use crate::{
    Estimator, Settings, Snapshot,
    wire::{Message, SongPosition},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Clock { serial: u64, stamp_ns: u64 },
    Control { message: Message, watermark: Option<u64> },
    UnknownLoss(Loss),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loss {
    PulsesOnly,
    PossibleTransport,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    Foreign,
    SameGeneration,
    InputOrder,
    ReceiptOrder,
    SerialOrder,
    Watermark,
    Exhausted,
    MissingPulse,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Start,
    Continue,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Intent {
    pub ordinal: u64,
    pub kind: Kind,
    pub watermark: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Count {
    pub generation: u64,
    pub identity: u64,
    pub intent: Intent,
    pub base: Option<u64>,
    /// Latest known serial. When the terminal boundary has no watermark,
    /// this is only the last observation and cannot establish a total.
    pub last: u64,
    pub end_unplaced: bool,
    pub discontinuity: bool,
    pub suspended: bool,
}
impl Count {
    pub fn offset(self) -> Option<u64> {
        if self.end_unplaced {
            return None;
        }
        self.last.checked_sub(self.base?)
    }
    pub fn total(self) -> Option<u64> {
        self.offset()?.checked_add(1)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PositionFact {
    pub position: SongPosition,
    pub ordinal: u64,
    pub watermark: Option<u64>,
    pub pending: Option<Kind>,
    pub active: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pending(Intent),
    IgnoredContinue,
    AlreadyStopped,
    Stopped,
    Position(PositionFact),
    Loss(Loss),
    Reopened,
    IdlePulse,
    Opened { count: Count, position: Option<PositionFact> },
    Advanced { count: Count, resumed: bool },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stall {
    pub instant_ns: u64,
    pub identity: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub prior_stall: Option<Stall>,
    pub retired: Option<Count>,
    pub action: Action,
    /// Omitted pulses since the previous observed Clock.
    pub gap: u64,
}

/// One generation of numbered Clock receipts. Ordinals and serials are
/// different domains. Serial one is the first Clock before any omissions.
/// Issue never-reused generations from one owner. Check queued input and
/// transferred snapshots against the live generation before use.
pub struct Source {
    clock: Estimator,
    ordinal: Option<u64>,
    receipt: u64,
    fact_ns: u64,
    clock_receipt: Option<u64>,
    pending_unplaced: bool,
    watermark: u64,
    active: Option<Count>,
    pending: Option<Intent>,
    latest: Option<PositionFact>,
    discontinuity: bool,
    consumed: bool,
    paired: bool,
    silent_stop: bool,
}
impl Source {
    pub fn new(generation: u64, settings: Settings) -> Self {
        Self {
            clock: Estimator::new(generation, settings),
            ordinal: None,
            receipt: 0,
            fact_ns: 0,
            clock_receipt: None,
            pending_unplaced: false,
            watermark: 0,
            active: None,
            pending: None,
            latest: None,
            discontinuity: false,
            consumed: false,
            paired: false,
            silent_stop: false,
        }
    }
    /// End the old generation at its receipt time, then start a fresh timeline.
    pub fn reopen(&mut self, generation: u64, now: u64) -> Result<Change, Reject> {
        if self.cadence().generation() == generation {
            return Err(Reject::SameGeneration);
        }
        let prior_stall = self.poll(self.cadence().generation(), now)?;
        let retired = self.retire_unplaced();
        *self = Self::new(generation, self.clock.settings);
        self.discontinuity = true;
        Ok(Change { prior_stall, retired, action: Action::Reopened, gap: 0 })
    }
    fn retire_unplaced(&mut self) -> Option<Count> {
        self.active.take().map(|count| Count { end_unplaced: true, ..count })
    }
    pub fn cadence(&self) -> Snapshot {
        self.clock.snapshot()
    }
    pub fn active(&self) -> Option<Count> {
        self.active
    }
    pub fn pending(&self) -> Option<Intent> {
        self.pending
    }
    pub fn phase_point(&self) -> Option<(u64, u64)> {
        let s = self.cadence();
        if self.paired { Some((s.serial()?, s.last_arrival()?)) } else { None }
    }
    /// Poll only after draining through this receipt instant.
    pub fn poll(&mut self, generation: u64, now: u64) -> Result<Option<Stall>, Reject> {
        if generation != self.cadence().generation() {
            return Err(Reject::Foreign);
        }
        if now < self.receipt {
            return Err(Reject::ReceiptOrder);
        }
        self.receipt = now;
        let stall = self.expire(now);
        if let Some(edge) = stall {
            self.fact_ns = edge.instant_ns;
        }
        Ok(stall)
    }
    fn expire(&mut self, now: u64) -> Option<Stall> {
        let s = self.cadence();
        let receipt = self.clock_receipt?;
        let deadline = s.last_admission().map_or(12_000_000_000, |(p, _)| (24 * p.p / u128::from(p.q)) as u64);
        if self.consumed || now - receipt <= deadline {
            return None;
        }
        self.consumed = true;
        let a = self.active.as_mut()?;
        if a.suspended {
            return None;
        }
        a.suspended = true;
        // The age test proves the first expired instant fits.
        Some(Stall { instant_ns: receipt + deadline + 1, identity: a.identity })
    }
    fn check(&self, generation: u64, ordinal: u64, receipt: Option<u64>, input: Input) -> Result<(), Reject> {
        if generation != self.cadence().generation() {
            return Err(Reject::Foreign);
        }
        if self.ordinal == Some(u64::MAX) {
            return Err(Reject::Exhausted);
        }
        if self.ordinal.is_some_and(|x| ordinal <= x) {
            return Err(Reject::InputOrder);
        }
        if receipt.is_some_and(|now| now < self.receipt) {
            return Err(Reject::ReceiptOrder);
        }
        match input {
            Input::Clock { serial, .. } => {
                if self.watermark == u64::MAX {
                    return Err(Reject::Exhausted);
                }
                if serial <= self.cadence().serial().unwrap_or(0) {
                    return Err(Reject::SerialOrder);
                }
                if serial <= self.watermark {
                    return Err(Reject::Watermark);
                }
            }
            Input::Control { message: Message::Clock, .. } => return Err(Reject::MissingPulse),
            Input::Control { watermark: Some(w), .. } if w < self.watermark => return Err(Reject::Watermark),
            _ => {}
        }
        Ok(())
    }
    /// One ordered receipt. Rejections cannot consume a due expiry.
    pub fn ingest(&mut self, generation: u64, ordinal: u64, now: u64, input: Input) -> Result<Change, Reject> {
        self.check(generation, ordinal, Some(now), input)?;
        self.reduce(generation, ordinal, now, input)
    }

    /// Place an ordered loss without a timestamp after its left neighbor.
    /// Supply that receipt in ns, or zero at timeline start. On a continuous
    /// reopen use the reopen instant. Every accepted input and emitted stall
    /// sets a lower bound. Empty polls do not. Returns the instant and change.
    pub fn ingest_untimed_loss(&mut self, generation: u64, ordinal: u64, left_ns: u64, loss: Loss) -> Result<(u64, Change), Reject> {
        let input = Input::UnknownLoss(loss);
        self.check(generation, ordinal, None, input)?;
        let at = left_ns.max(self.fact_ns);
        Ok((at, self.reduce(generation, ordinal, at, input)?))
    }

    fn reduce(&mut self, generation: u64, ordinal: u64, now: u64, input: Input) -> Result<Change, Reject> {
        let prior_stall = self.expire(now);
        self.receipt = self.receipt.max(now);
        self.fact_ns = now;
        self.ordinal = Some(ordinal);
        let mut retired = None;
        let mut gap = 0;
        let action = match input {
            Input::UnknownLoss(loss) => {
                self.silent_stop = false;
                match loss {
                    Loss::PulsesOnly => {
                        if let Some(a) = self.active.as_mut() {
                            a.discontinuity = true;
                            a.base = None;
                        }
                        self.pending_unplaced = self.pending.is_some();
                    }
                    Loss::PossibleTransport => {
                        self.discontinuity = true;
                        retired = self.retire_unplaced();
                        self.pending = None;
                        self.pending_unplaced = false;
                        self.latest = None;
                    }
                }
                self.clock.unknown_loss(generation).map_err(|_| Reject::Foreign)?;
                Action::Loss(loss)
            }
            Input::Clock { serial, stamp_ns } => {
                self.silent_stop = false;
                let old = self.cadence().serial().unwrap_or(0);
                gap = serial - old - 1;
                let action = if let Some(intent) = self.pending.take() {
                    retired = self.active.take();
                    let interrupted = core::mem::take(&mut self.pending_unplaced);
                    let base = if interrupted { None } else { intent.watermark.or_else(|| (gap == 0).then_some(old)).map(|w| w + 1) };
                    let count = Count {
                        generation,
                        identity: ordinal,
                        intent,
                        base,
                        last: serial,
                        end_unplaced: false,
                        discontinuity: core::mem::take(&mut self.discontinuity) || interrupted,
                        suspended: false,
                    };
                    self.active = Some(count);
                    Action::Opened { count, position: self.latest.take() }
                } else if let Some(a) = self.active.as_mut() {
                    let resumed = core::mem::take(&mut a.suspended);
                    a.last = serial;
                    Action::Advanced { count: *a, resumed }
                } else {
                    Action::IdlePulse
                };
                self.watermark = serial;
                // The checks above cover the estimator's entire refusal domain.
                self.clock.data.future = stamp_ns > now;
                if self.clock.data.future {
                    // Consume the count without moving the timing watermark.
                    self.clock.data.serial = Some(serial);
                    self.clock.data.events = crate::Events { known_gap: old != 0 && gap != 0, ..crate::Events::default() };
                    self.clock.recover();
                    self.clock.sync();
                    self.paired = false;
                } else {
                    self.clock.pulse(generation, serial, stamp_ns).map_err(|_| Reject::SerialOrder)?;
                    self.paired = !self.cadence().events().rollback;
                }
                self.clock_receipt = Some(now);
                self.consumed = false;
                action
            }
            Input::Control { message, watermark } => {
                if let Some(w) = watermark {
                    // Known omitted Clocks still establish activity while stopped.
                    if w > self.watermark {
                        self.silent_stop = false;
                    }
                    self.watermark = w;
                }
                if self.pending.is_none()
                    && let Some(a) = self.active.as_mut()
                {
                    a.last = self.watermark;
                    a.end_unplaced = watermark.is_none() && matches!(message, Message::Start | Message::Stop);
                }
                match message {
                    Message::Clock => return Err(Reject::MissingPulse),
                    Message::Position(position) => {
                        let fact = PositionFact {
                            position,
                            ordinal,
                            watermark,
                            pending: self.pending.map(|p| p.kind),
                            active: self.active.map(|a| a.identity),
                        };
                        self.latest = Some(fact);
                        Action::Position(fact)
                    }
                    Message::Stop => {
                        self.silent_stop = true;
                        self.pending_unplaced = false;
                        retired = self.active.take();
                        if self.pending.take().is_some() || retired.is_some() {
                            self.latest = None;
                            Action::Stopped
                        } else {
                            Action::AlreadyStopped
                        }
                    }
                    Message::Continue if self.active.is_some() || self.pending.is_some_and(|p| p.kind == Kind::Start) => Action::IgnoredContinue,
                    Message::Start | Message::Continue => {
                        if self.silent_stop {
                            // Keep admission, timeout and transport evidence across the cut.
                            self.clock.clear();
                            self.clock.sync();
                        }
                        self.silent_stop = false;
                        if self.active.is_some() && self.pending.is_none() {
                            self.latest = None
                        }
                        let kind = if message == Message::Start { Kind::Start } else { Kind::Continue };
                        let intent = Intent { ordinal, kind, watermark };
                        self.pending = Some(intent);
                        self.pending_unplaced = false;
                        Action::Pending(intent)
                    }
                }
            }
        };
        Ok(Change { prior_stall, retired, action, gap })
    }
    /// Fixed 12+7 observation. Action delivery is separate and ordered.
    pub fn words(&self) -> [u64; 19] {
        let mut w = [0; 19];
        w[..12].copy_from_slice(&self.cadence().words());
        w[12] = self.ordinal.unwrap_or_default();
        w[18] = u64::from(self.ordinal.is_some()) | (u64::from(self.discontinuity || self.pending_unplaced) << 1) | (u64::from(self.paired) << 2);
        if let Some(a) = self.active {
            w[13] = a.identity;
            w[18] |= u64::from(a.end_unplaced) << 10;
            w[14] = a.base.unwrap_or_default();
            w[15] = a.last;
            w[16] = a.intent.ordinal;
            w[18] |= 8
                | (u64::from(a.intent.kind == Kind::Continue) << 4)
                | (u64::from(a.suspended) << 5)
                | (u64::from(a.discontinuity) << 6)
                | (u64::from(a.base.is_none()) << 7);
        }
        if let Some(p) = self.pending {
            w[18] |= u64::from(self.pending_unplaced) << 11;
            w[17] = p.ordinal;
            w[18] |= 256 | (u64::from(p.kind == Kind::Continue) << 9);
        }
        w
    }
}
