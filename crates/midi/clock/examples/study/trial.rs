// Offline only. Compiled inside a temporary copy of the source module.
use crate::{Period, Point, Trigger};

fn copy_fit(f: &Estimator) -> Estimator {
    Estimator { settings: f.settings, data: f.data, points: f.points, len: f.len, last: f.last, pending: f.pending }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Frozen,
    Keep,
    Remove,
    Third,
}

struct Trial {
    s: Source,
    mode: Mode,
    prior: Option<Estimator>,
    clean: usize,
    skipped: bool,
    third: Option<(Estimator, Snapshot)>,
    held: Option<Snapshot>,
    exceptions: usize,
    short: usize,
    ties: usize,
}

impl Trial {
    fn new(settings: Settings, mode: Mode) -> Self {
        let mut s = Source::new(1, settings);
        s.ingest(1, 1, 0, Input::Control { message: Message::Start, watermark: Some(0) }).unwrap();
        Self { s, mode, prior: None, clean: 24, skipped: false, third: None, held: None, exceptions: 0, short: 0, ties: 0 }
    }

    fn step(&mut self, p: Pulse, ordinal: u64) -> (Option<Period>, bool) {
        let Pulse { serial, stamp, now, loss, .. } = p;
        // An interrupted third interval must not commit a two-point decision.
        if self.third.is_some() && (loss || before_break(&self.s, p)) {
            let (mut long, base) = self.third.take().unwrap();
            long.settings.trigger = self.s.clock.settings.trigger;
            long.data.admission = base.admission;
            long.data.current = false;
            self.s.clock = long;
        }
        if loss {
            self.s.ingest(1, ordinal - 1, now, Input::UnknownLoss(Loss::PulsesOnly)).unwrap();
            self.prior = None;
            self.held = None;
            self.third = None;
            self.clean = 0;
        }
        let tie_mode = matches!(self.mode, Mode::Keep | Mode::Remove);
        let before = self.s.cadence();
        let backup = (self.mode == Mode::Third && self.third.is_none() && self.held.is_none()).then(|| copy_fit(&self.s.clock));
        let prior = tie_mode.then(|| copy_fit(&self.s.clock));
        let trigger = self.s.clock.settings.trigger;
        // The first interval across a timing hole cannot initiate a step.
        if self.skipped {
            self.s.clock.settings.trigger = None;
        }
        self.skipped = false;
        let change = self.s.ingest(1, ordinal, now, Input::Clock { serial, stamp_ns: stamp }).unwrap();
        self.s.clock.settings.trigger = trigger;
        let e = self.s.cadence().events();
        self.short += usize::from(e.short);
        self.ties += usize::from(e.tied);
        let stall = change.prior_stall.is_some();
        let broken = e.rollback || e.known_gap || e.prior_expiry || stall || loss;
        if let Some(mut prev) = prior {
            let full = |v: Snapshot| v.period(now).is_some() && v.retained_intervals() == 12 && !v.pending_step();
            if e.tied && !broken && self.clean >= 24 && full(before) && self.prior.as_ref().is_some_and(|fit| full(fit.snapshot())) {
                if self.mode == Mode::Remove {
                    prev = self.prior.take().unwrap();
                }
                // Preserve real arrival and serial watermarks for the next floor check.
                // Only the line and admission clock are rolled back.
                let admission = prev.data.admission;
                prev.last = Some(Point { i: serial, ns: stamp });
                prev.data.serial = Some(serial);
                prev.data.arrival = Some(stamp);
                prev.data.events = e;
                self.s.clock = prev;
                self.s.paired = false;
                self.skipped = true;
                self.exceptions += 1;
                self.prior = None;
                assert_eq!(self.s.cadence().last_admission(), admission);
                assert_eq!(self.s.phase_point(), None);
            } else {
                self.prior = Some(prev);
            }
            self.clean = if broken || e.short { 0 } else { self.clean + 1 };
        }
        if self.mode == Mode::Third {
            if broken || e.short || e.span_cancelled {
                self.third = None;
                self.held = None;
            } else if let Some((mut long, base)) = self.third.take() {
                // Native two-interval candidate just received its third interval.
                let fit = &self.s.clock;
                let [a, b, c, ..] = fit.points;
                let intervals = [b.ns - a.ns, c.ns - b.ns, stamp - c.ns];
                let low = *intervals.iter().min().unwrap();
                let high = *intervals.iter().max().unwrap();
                let old = base.raw.unwrap();
                let sign = |dt| (u128::from(dt) * u128::from(old.q)).cmp(&old.p);
                let t = trigger.unwrap();
                if sign(low) != sign(high) || 65536 * u128::from(high - low) > u128::from(t.consistency) * u128::from(low) {
                    long.pulse(1, serial, stamp).unwrap();
                    long.settings.trigger = trigger;
                    self.s.clock = long;
                }
            } else if let Some(base) = self.held.take() {
                if e.inconsistent || e.truncated {
                    let mut long = self.prior.take().unwrap();
                    long.pulse(1, serial, stamp).unwrap();
                    if e.inconsistent {
                        long.settings.trigger = trigger;
                        self.s.clock = long;
                    } else if self.s.cadence().period(now).is_some() {
                        self.third = Some((long, base));
                        self.s.clock.data.admission = base.admission;
                        self.s.paired = false;
                        return (base.period(now), stall);
                    }
                }
            } else if self.s.cadence().pending_step() {
                let mut long = backup.unwrap();
                long.settings.trigger = None;
                long.pulse(1, serial, stamp).unwrap();
                self.prior = Some(long);
                self.held = Some(before);
                self.s.paired = false;
                self.exceptions += 1;
                return (before.period(now), stall);
            }
        }
        (self.s.cadence().period(now), stall)
    }
}

fn before_break(s: &Source, p: Pulse) -> bool {
    let v = s.cadence();
    v.serial() != Some(p.serial - 1) || v.lost(p.stamp) || v.last_arrival().is_some_and(|t| p.stamp < t)
}
