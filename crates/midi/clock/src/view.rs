use super::Events;

/// Unreduced nanoseconds per pulse, with a positive denominator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Period {
    pub p: u128,
    pub q: u64,
}

/// A historical period does not establish current tempo or phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeriodChoice {
    /// The fit is usable at the queried instant.
    Current(Period),
    /// Last admitted fit and its arrival timestamp in nanoseconds.
    Held { period: Period, admitted_ns: u64 },
}

/// Observations behind a current period. A full window does not prove regular timing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Support {
    /// Intervals between retained observations.
    pub intervals: u8,
    /// Configured interval capacity.
    pub window: u8,
    /// At least one serial between retained points is absent from the fit.
    /// This can follow a timestamp rollback even if every pulse arrived.
    pub bridged: bool,
}

/// Diagnostics and historical admission survive a withdrawal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Snapshot {
    generation: u64,
    width: u8,
    pub(super) serial: Option<u64>,
    pub(super) arrival: Option<u64>,
    pub(super) raw: Option<Period>,
    pub(super) admission: Option<(Period, u64)>,
    pub(super) rollbacks: u64,
    pub(super) points: u8,
    pub(super) span: u8,
    pub(super) current: bool,
    pub(super) future: bool,
    pub(super) events: Events,
    pub(super) latched: bool,
    pub(super) recovering: bool,
    pub(super) armed: bool,
    pub(super) quarantined: bool,
    pub(super) clean: u8,
}

impl Snapshot {
    /// Decode a coherent same-version transfer. Reject invalid arithmetic
    /// domains and noncanonical fields. This cannot authenticate the producer.
    pub fn from_words(w: [u64; 12]) -> Option<Self> {
        let status = w[11];
        let flag = |bit: u32| status & (1u64 << (23 + bit)) != 0;
        let period = |i: usize| Period { p: u128::from(w[i]) | (u128::from(w[i + 1]) << 64), q: w[i + 2] };
        let v = Self {
            generation: w[0],
            width: (status & 31) as u8,
            serial: flag(0).then_some(w[1]),
            arrival: flag(1).then_some(w[2]),
            raw: flag(2).then(|| period(3)),
            admission: flag(3).then(|| (period(6), w[9])),
            current: flag(4),
            future: flag(26),
            latched: flag(10),
            recovering: flag(11),
            armed: flag(13),
            quarantined: flag(19),
            rollbacks: w[10],
            points: ((status >> 18) & 31) as u8,
            span: (status >> 10) as u8,
            clean: ((status >> 43) & 31) as u8,
            events: Events {
                tied: flag(5),
                known_gap: flag(6),
                rollback: flag(7),
                unknown_loss: flag(8),
                prior_expiry: flag(9),
                span_eviction: flag(12),
                span_cancelled: flag(25),
                truncated: flag(14),
                out_of_range: flag(16),
                short: flag(17),
                inconsistent: flag(18),
            },
        };
        let admitted = |p: Period| (1..1 << 26).contains(&p.q) && (2_500_000 * u128::from(p.q)..=500_000_000 * u128::from(p.q)).contains(&p.p);
        if !(2..=24).contains(&v.width)
            || v.points > v.width + 1
            || v.retained_intervals() > v.span
            || v.clean >= 24
            || (!v.quarantined && v.clean != 0)
            || v.serial.is_some() != (v.arrival.is_some() || v.future)
            || (v.future && (!v.recovering || v.points != 0 || v.raw.is_some() || v.armed || v.serial == Some(0)))
            || (v.points > 0 && v.arrival.is_none())
            || v.admission.is_some_and(|(p, t)| !admitted(p) || Some(t) > v.arrival)
            || v.raw.is_some_and(|p| p.q == 0 || p.q >= 1 << 26 || p.p >= 1 << 82)
            || (v.current
                && (v.points < 2 || v.latched || v.recovering || v.armed || v.quarantined || v.raw.is_none() || v.raw != v.admission.map(|a| a.0)))
            || v.words() != w
        {
            return None;
        }
        Some(v)
    }
    pub(super) fn empty(generation: u64, width: usize) -> Self {
        Self { generation, width: width as u8, ..Self::default() }
    }
    pub fn generation(self) -> u64 {
        self.generation
    }
    pub fn events(self) -> Events {
        self.events
    }
    pub fn last_arrival(self) -> Option<u64> {
        self.arrival
    }
    /// The latest source Clock was counted but its stamp exceeded its receipt.
    /// Sample once per accepted Clock. Controls do not clear this flag.
    pub fn future_stamp(self) -> bool {
        self.future
    }
    pub fn serial(self) -> Option<u64> {
        self.serial
    }
    pub fn last_admission(self) -> Option<(Period, u64)> {
        self.admission
    }
    pub fn diagnostic_fit(self) -> Option<Period> {
        self.raw
    }
    pub fn pending_step(self) -> bool {
        self.armed
    }
    pub fn rollback_count(self) -> u64 {
        self.rollbacks
    }
    pub fn points(self) -> u8 {
        self.points
    }
    /// Configured interval capacity (2 through 24), or zero for an
    /// unconfigured default snapshot.
    pub fn window_intervals(self) -> u8 {
        self.width
    }
    /// Intervals between retained observations, even during withdrawal.
    /// This does not describe the history behind a held period.
    pub fn retained_intervals(self) -> u8 {
        self.points.saturating_sub(1)
    }
    pub fn serial_span(self) -> u8 {
        self.span
    }
    pub fn recovering(self) -> bool {
        self.recovering
    }
    pub fn quarantine_count(self) -> Option<u8> {
        self.quarantined.then_some(self.clean)
    }
    /// Age in ns and whether the query preceded the latest arrival.
    pub fn age(self, now: u64) -> Option<(u64, bool)> {
        self.arrival.map(|t| (now.saturating_sub(t), now < t))
    }
    pub(super) fn timeout(self, now: u64) -> bool {
        let Some((age, _)) = self.age(now) else { return false };
        let period = self.admission.map_or(Period { p: 500_000_000, q: 1 }, |a| a.0);
        u128::from(age) * u128::from(period.q) > 24 * period.p
    }
    pub fn lost(self, now: u64) -> bool {
        self.latched || self.timeout(now)
    }
    pub fn period(self, now: u64) -> Option<Period> {
        self.raw.filter(|_| self.current && !self.age(now).is_some_and(|(_, early)| early) && !self.lost(now))
    }
    /// Support for [Self::period] at the same instant. Returns None before
    /// admission, during withdrawal and on expiry, even with a full buffer.
    pub fn current_support(self, now_ns: u64) -> Option<Support> {
        self.period(now_ns)?;
        let intervals = self.retained_intervals();
        Some(Support { intervals, window: self.window_intervals(), bridged: self.serial_span() > intervals })
    }
    /// Prefer the current fit, otherwise hold the last admission if any.
    /// Use the same timestamp domain as [Self::period].
    pub fn period_choice(self, now_ns: u64) -> Option<PeriodChoice> {
        if self.age(now_ns)?.1 {
            return None;
        }
        if let Some(period) = self.period(now_ns) {
            return Some(PeriodChoice::Current(period));
        }
        let (period, admitted_ns) = self.last_admission()?;
        Some(PeriodChoice::Held { period, admitted_ns })
    }

    /// Display only. Normalize in integers before rounding the significand.
    pub fn bpm(self, now: u64) -> Option<f64> {
        let Period { p, q } = self.period(now)?;
        let a = 2_500_000_000 * u128::from(q);
        let e = 127 - (a / p).leading_zeros();
        let sig = rounded(a, p, 52 - e);
        Some(f64::from_bits((u64::from(e + 1022) << 52) + sig as u64))
    }
    /// Fixed-point tick increment in units of 2^-70 ticks per frame.
    /// None if settings or rate are invalid, unavailable or insufficiently warm.
    pub fn advance(self, now: u64, minimum: u8, duration_fs: u64) -> Option<u128> {
        if !(1..=self.width).contains(&minimum) || minimum > self.retained_intervals() || !(1..=1 << 40).contains(&duration_fs) {
            return None;
        }
        let Period { p, q } = self.period(now)?;
        let a = 40 * u128::from(duration_fs) * u128::from(q);
        let b = 1_000_000 * p;
        if a > 4 * b {
            return None;
        }
        let result = rounded(a, b, 70);
        (result != 0).then_some(result)
    }

    /// Fixed word layout from ADR 0027. No application transport state.
    pub fn words(self) -> [u64; 12] {
        let mut out = [0; 12];
        out[0] = self.generation;
        out[1] = self.serial.unwrap_or_default();
        out[2] = self.arrival.unwrap_or_default();
        if let Some(Period { p, q }) = self.raw {
            out[3] = p as u64;
            out[4] = (p >> 64) as u64;
            out[5] = q;
        }
        if let Some((Period { p, q }, stamp)) = self.admission {
            out[6] = p as u64;
            out[7] = (p >> 64) as u64;
            out[8] = q;
            out[9] = stamp;
        }
        out[10] = self.rollbacks;
        let f = self.events;
        let flags = [
            self.serial.is_some(),
            self.arrival.is_some(),
            self.raw.is_some(),
            self.admission.is_some(),
            self.current,
            f.tied,
            f.known_gap,
            f.rollback,
            f.unknown_loss,
            f.prior_expiry,
            self.latched,
            self.recovering,
            f.span_eviction,
            self.armed,
            f.truncated,
            self.serial == Some(u64::MAX),
            f.out_of_range,
            f.short,
            f.inconsistent,
            self.quarantined,
        ];
        out[11] = u64::from(self.width)
            | (u64::from(self.retained_intervals()) << 5)
            | (u64::from(self.span) << 10)
            | (u64::from(self.points) << 18)
            | (u64::from(self.clean) << 43)
            | (u64::from(f.span_cancelled) << 48)
            | (u64::from(self.future) << 49);
        for (i, b) in flags.into_iter().enumerate() {
            out[11] |= u64::from(b) << (23 + i)
        }
        out
    }
}

// Remainder stays below the denominator, which is less than 2^102.
fn rounded(a: u128, b: u128, bits: u32) -> u128 {
    let (mut code, mut rem) = (a / b, a % b);
    for _ in 0..bits {
        code *= 2;
        rem *= 2;
        if rem >= b {
            rem -= b;
            code += 1
        }
    }
    code + u128::from(rem * 2 > b || (rem * 2 == b && code & 1 == 1))
}
