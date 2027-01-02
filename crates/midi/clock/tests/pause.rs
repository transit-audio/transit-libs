use transit_midi_clock::{
    Settings, Snapshot, Trigger,
    source::*,
    wire::{Message, SongPosition},
};

const MS: u64 = 1_000_000;

struct Replay {
    source: Source,
    ordinal: u64,
    serial: u64,
}
impl Replay {
    fn new(trigger: bool) -> Self {
        let step = Trigger { residual_ns: 3_000_000, fraction: 16_384, growth: 16_384, consistency: 16_384 };
        Self { source: Source::new(1, Settings::new(12, 1_250_000, trigger.then_some(step)).unwrap()), ordinal: 0, serial: 0 }
    }
    fn send(&mut self, now: u64, input: Input) -> Action {
        self.ordinal += 1;
        let change = self.source.ingest(1, self.ordinal, now, input).unwrap();
        assert!(change.prior_stall.is_none());
        let view = self.source.cadence();
        assert_eq!(Snapshot::from_words(view.words()), Some(view));
        change.action
    }
    fn control(&mut self, now: u64, message: Message) -> Action {
        self.send(now, Input::Control { message, watermark: Some(self.serial) })
    }
    fn clock(&mut self, now: u64) -> Action {
        self.serial += 1;
        self.send(now, Input::Clock { serial: self.serial, stamp_ns: now })
    }
    fn prime(&mut self, active: bool) {
        if active {
            self.control(0, Message::Start);
        }
        for t in [0, 20, 40, 60] {
            self.clock(t * MS);
        }
    }
}

const PAUSES: [u64; 5] = [40 * MS, 100 * MS, 200 * MS, 480 * MS, 480 * MS + 1];

#[test]
fn delivery_floor_survives_a_fit_break() {
    for loss in [None, Some(Loss::PulsesOnly), Some(Loss::PossibleTransport)] {
        for delta in [0, MS, 1_249_999, 1_250_000] {
            let mut r = Replay::new(false);
            r.control(0, Message::Start);
            for i in 0..8 {
                r.clock(i * 20 * MS);
            }
            let last = 140 * MS;
            let held = r.source.cadence().last_admission();
            if let Some(kind) = loss {
                r.send(last, Input::UnknownLoss(kind));
            } else {
                r.control(last, Message::Stop);
                r.control(last, Message::Continue);
            }
            let first = last + delta;
            r.clock(first);
            let view = r.source.cadence();
            let short = delta < 1_250_000;
            assert_eq!(view.events().tied, delta == 0);
            assert_eq!(view.events().short, short);
            assert_eq!(view.quarantine_count(), short.then_some(0));
            assert_eq!(view.last_admission(), held);
            assert_eq!(view.period(first), None);
            for i in 1..=24 {
                let now = first + i * 20 * MS;
                r.clock(now);
                assert_eq!(r.source.cadence().bpm(now), (!short || i == 24).then_some(125.0));
            }
        }
    }
}

#[test]
fn silent_return_preserves_history_expiry_and_opening() {
    for gap in PAUSES.into_iter().chain([20 * MS]) {
        for active in [false, true] {
            for trigger in [false, true] {
                let mut r = Replay::new(trigger);
                r.prime(active);
                let before = r.source.cadence();
                let t = 60 * MS + gap;
                assert_eq!(r.control(60 * MS, Message::Stop), if active { Action::Stopped } else { Action::AlreadyStopped });
                r.control(t, Message::Continue);
                let cut = r.source.cadence();
                assert_eq!(cut.points(), 0);
                assert_eq!(cut.current_support(t), None);
                assert_eq!((cut.retained_intervals(), cut.window_intervals()), (0, 12));
                assert!(matches!(cut.period_choice(t), Some(transit_midi_clock::PeriodChoice::Held { .. })));
                assert_eq!(cut.last_admission(), before.last_admission());
                assert_eq!(cut.period(t), None);
                assert_eq!(cut.lost(t), gap > 480 * MS);
                assert_eq!(r.source.phase_point(), Some((4, 60 * MS)));
                assert!(!cut.events().unknown_loss);
                let Action::Opened { count, .. } = r.clock(t) else { panic!() };
                assert_eq!(count.base, Some(5));
                assert_eq!(count.offset(), Some(0));
                assert!(!count.suspended && !count.discontinuity);
                let first = r.source.cadence();
                assert_eq!(first.events().prior_expiry, gap > 480 * MS);
                assert_eq!(first.last_admission(), before.last_admission());
                assert_eq!(first.period(t), None);
                assert!(matches!(r.clock(t + 20 * MS), Action::Advanced { resumed: false, .. }));
                assert_eq!(r.source.cadence().bpm(t + 20 * MS), Some(125.0));
                let resumed = r.source.cadence();
                assert_eq!(resumed.current_support(t + 20 * MS).unwrap().intervals, 1);
                assert_eq!((resumed.retained_intervals(), resumed.window_intervals()), (1, 12));
            }
        }
    }
}

#[test]
fn stopped_activity_keeps_the_line_even_if_it_later_goes_quiet() {
    for gap in PAUSES {
        let mut r = Replay::new(true);
        r.prime(true);
        r.control(60 * MS, Message::Stop);
        let mut t = 80 * MS;
        while t < 60 * MS + gap {
            r.clock(t);
            t += 20 * MS;
        }
        let before = r.source.cadence();
        r.control(60 * MS + gap, Message::Continue);
        assert_eq!(r.source.cadence(), before);
        let Action::Opened { count, .. } = r.clock(t) else { panic!() };
        assert_eq!(count.base, Some(r.serial));
        assert_eq!(r.source.cadence().bpm(t), Some(125.0));
    }
    let mut r = Replay::new(false);
    r.prime(true);
    r.control(61 * MS, Message::Stop);
    r.clock(80 * MS);
    r.clock(100 * MS);
    r.control(250 * MS, Message::Continue);
    r.clock(260 * MS);
    assert_eq!(r.source.cadence().points(), 7);
}

#[test]
fn pending_step_cannot_cross_a_silent_pause() {
    // Synthetic millisecond timings modeling two short hardware returns.
    for [a, b, c, d, e, f, g, h] in [[13, 26, 41, 111, 169, 250, 263, 276], [14, 26, 42, 112, 170, 250, 264, 276]] {
        let mut r = Replay::new(true);
        r.control(0, Message::Start);
        for t in [0, a, b, c, d] {
            r.clock(t * MS);
        }
        assert!(r.source.cadence().pending_step());
        r.control(e * MS, Message::Stop);
        r.control(f * MS, Message::Continue);
        assert!(!r.source.cadence().pending_step());
        r.clock(g * MS);
        r.clock(h * MS);
        let p = r.source.cadence().period(h * MS).unwrap();
        assert_eq!(p.p, u128::from((h - g) * MS) * u128::from(p.q));
    }
}

#[test]
fn pause_cannot_bypass_quarantine() {
    let mut r = Replay::new(false);
    r.prime(true);
    r.clock(61 * MS);
    r.clock(81 * MS);
    assert_eq!(r.source.cadence().quarantine_count(), Some(1));
    r.control(82 * MS, Message::Stop);
    r.control(90 * MS, Message::Continue);
    for i in 0..=24 {
        let t = (100 + 20 * i) * MS;
        r.clock(t);
        assert_eq!(r.source.cadence().period(t).is_some(), i == 24);
    }
}

#[test]
fn intervening_activity_and_start_cancel_the_match() {
    let mut r = Replay::new(false);
    r.prime(true);
    let initial = r.source.cadence();
    assert_eq!(r.control(60 * MS, Message::Continue), Action::IgnoredContinue);
    r.control(60 * MS, Message::Stop);
    r.serial += 1; // Omitted Clock known through Continue's watermark.
    r.control(80 * MS, Message::Continue);
    assert_eq!(r.source.cadence(), initial);
    r.control(81 * MS, Message::Stop);
    r.control(82 * MS, Message::Start);
    assert_eq!(r.control(83 * MS, Message::Continue), Action::IgnoredContinue);
    assert_eq!(r.source.cadence(), initial);
}

#[test]
fn controls_inside_one_interval_and_rejected_clock() {
    let mut r = Replay::new(false);
    r.prime(true);
    r.control(62 * MS, Message::Stop);
    r.control(64 * MS, Message::Position(SongPosition::new(7).unwrap()));
    assert!(r.source.ingest(1, r.ordinal + 1, 66 * MS, Input::Clock { serial: 4, stamp_ns: 66 * MS }).is_err());
    r.send(70 * MS, Input::Control { message: Message::Continue, watermark: None });
    assert!(matches!(r.clock(80 * MS), Action::Opened { position: Some(_), .. }));
    assert_eq!(r.source.cadence().points(), 1);
    r.clock(100 * MS);
    assert_eq!(r.source.cadence().bpm(100 * MS), Some(125.0));
}
