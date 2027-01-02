//! Run with cargo run -p transit-midi-clock --features test-support --example adapter
use transit_midi_clock::{
    Settings,
    checks::{Action, Adapter, Observation as O, Policy, check},
    source::{Input, Loss, Source},
};

struct Recorder {
    policy: Policy,
    owner: Option<u64>,
    source: Source,
    ordinal: u64,
    receipt: u64,
    producer: u64,
    clock: u64,
    queued: [Option<Action>; 2],
    used: [Option<u64>; 4],
    stalled: bool,
    marked: Option<bool>,
    rejected: bool,
}
impl Recorder {
    fn new(policy: Policy) -> Self {
        Self {
            policy,
            owner: None,
            source: Source::new(0, Settings::new(12, 1_250_000, None).unwrap()),
            ordinal: 0,
            receipt: 0,
            producer: 0,
            clock: 0,
            queued: [None; 2],
            used: [None; 4],
            stalled: false,
            marked: None,
            rejected: false,
        }
    }
}
impl Adapter for Recorder {
    fn reset(&mut self) {
        *self = Self::new(self.policy);
    }
    fn step(&mut self, action: Action) -> Option<O> {
        let g = self.source.cadence().generation();
        self.ordinal += 1;
        Some(match action {
            Action::Open { owner, generation } => {
                if self.used.contains(&Some(generation)) || self.owner.is_some_and(|old| old != owner) {
                    return Some(O::Refused);
                }
                *self.used.iter_mut().find(|x| x.is_none())? = Some(generation);
                self.source.reopen(generation, self.receipt).ok()?;
                self.owner = Some(owner);
                self.receipt = 0;
                self.producer = 0;
                self.clock = 0;
                self.queued = [None; 2];
                self.stalled = false;
                self.marked = None;
                self.rejected = false;
                O::Opened { owner, generation: self.source.cadence().generation() }
            }
            Action::Clock { generation, device_ns, receipt, unrelated, residual_ns, queued } => {
                if unrelated || generation != g {
                    return Some(O::Refused);
                }
                if queued {
                    *self.queued.iter_mut().find(|x| x.is_none())? =
                        Some(Action::Clock { generation, device_ns, receipt, unrelated, residual_ns, queued: false });
                    return Some(O::Queued);
                }
                let stamp = device_ns.checked_sub(1_000_000_000)?.checked_add(residual_ns)?;
                let serial = self.source.cadence().serial().unwrap_or(0) + 1;
                self.stalled |=
                    self.source.ingest(generation, self.ordinal, receipt, Input::Clock { serial, stamp_ns: stamp }).ok()?.prior_stall.is_some();
                self.receipt = receipt;
                self.producer = receipt;
                self.clock = receipt;
                self.rejected |= self.source.cadence().future_stamp();
                O::Submitted { generation, stamp, receipt }
            }
            Action::Loss { .. } => {
                let anchor = self.producer;
                self.stalled |= self.source.ingest_untimed_loss(g, self.ordinal, anchor, Loss::PulsesOnly).ok()?.1.prior_stall.is_some();
                O::Anchor(anchor)
            }
            Action::Control { message, receipt, watermark } => {
                let policy = self.policy;
                let submitted = match policy {
                    Policy::StripAll => None,
                    Policy::RejectMixed if *self.marked.get_or_insert(watermark.is_some()) != watermark.is_some() => {
                        return Some(O::RejectedControl(policy));
                    }
                    Policy::RejectMixed => watermark,
                };
                self.stalled |=
                    self.source.ingest(g, self.ordinal, receipt, Input::Control { message, watermark: submitted }).ok()?.prior_stall.is_some();
                self.receipt = receipt;
                self.producer = receipt;
                O::Control { submitted, policy }
            }
            Action::Drain(query) => {
                for a in core::mem::take(&mut self.queued).into_iter().flatten() {
                    self.step(a)?;
                }
                self.receipt = query;
                let stalled = self.source.poll(g, query).ok()?.is_some() | core::mem::take(&mut self.stalled);
                let s = self.source.cadence();
                O::View {
                    query,
                    serial: s.serial().unwrap_or(0),
                    last_receipt: self.clock,
                    counting: self.source.active().is_some_and(|a| !a.suspended),
                    stalled,
                    lost: s.lost(query),
                    current: s.period(query).is_some(),
                    rejected_arrival: core::mem::take(&mut self.rejected),
                }
            }
        })
    }
}
fn main() {
    for policy in [Policy::RejectMixed, Policy::StripAll] {
        let report = check(&mut Recorder::new(policy));
        assert!(report.passed(), "{report:#?}");
        assert_eq!(report.policy, Some(policy));
    }
}
#[test]
fn both_policies() {
    main()
}

#[cfg(test)]
mod faults {
    use super::*;
    use transit_midi_clock::checks::{Outcome, Rule::*};
    struct Fault(Recorder, fn(Action, O) -> Option<O>);
    impl Adapter for Fault {
        fn reset(&mut self) {
            self.0.reset()
        }
        fn step(&mut self, a: Action) -> Option<O> {
            (self.1)(a, self.0.step(a)?)
        }
    }
    fn run(f: fn(Action, O) -> Option<O>) -> transit_midi_clock::checks::Report {
        check(&mut Fault(Recorder::new(Policy::RejectMixed), f))
    }
    #[test]
    fn pin_all_eight_rules() {
        let mapping = run(|_, mut o| {
            if let O::Submitted { stamp, receipt, .. } = &mut o {
                *stamp = *receipt;
            }
            Some(o)
        });
        let Outcome::Violated(w) = mapping.result(Mapping) else { panic!() };
        assert_eq!(w.prefix.len(), 2);
        assert_eq!(w.case, "delayed");
        assert_ne!(Some(w.expected), w.observed);
        let stale = run(|a, o| Some(if matches!(a, Action::Clock { unrelated: false, .. }) && o == O::Refused { O::Queued } else { o }));
        let late = run(|a, o| Some(if let Action::Loss { discovered } = a { O::Anchor(discovered) } else { o }));
        let unmapped = run(|a, o| Some(if matches!(a, Action::Clock { unrelated: true, .. }) { O::Queued } else { o }));
        let query = run(|_, mut o| {
            if let O::View { query, .. } = &mut o {
                *query = 40_000_000;
            }
            Some(o)
        });
        let stall = run(|_, mut o| {
            if let O::View { stalled, .. } = &mut o {
                *stalled = false;
            }
            Some(o)
        });
        let mixed = run(|a, o| {
            Some(if let (Action::Control { watermark, .. }, O::RejectedControl(policy)) = (a, o) {
                O::Control { submitted: watermark, policy }
            } else {
                o
            })
        });
        let leading = run(|_, mut o| {
            if let O::View { serial: 5, lost, .. } = &mut o {
                *lost = false;
            }
            Some(o)
        });
        for (rule, report) in [
            (Ownership, stale),
            (LossAnchor, late),
            (UnknownOrigin, unmapped),
            (QueryTime, query),
            (Silence, stall),
            (Watermarks, mixed),
            (Leading, leading),
        ] {
            assert!(!report.passed());
            assert!(matches!(report.result(rule), Outcome::Violated(_)), "{rule:?}: {report:?}");
        }
    }
    #[test]
    fn missing_and_shortest() {
        let absent = run(|_, _| None);
        assert!(!absent.passed());
        assert_eq!(absent.policy, None);
        assert!(matches!(absent.result(Leading), Outcome::Incomplete(_)));
        let r = run(|_, mut o| {
            if let O::Submitted { stamp, .. } = &mut o {
                *stamp += 1;
            }
            Some(o)
        });
        let Outcome::Violated(w) = r.result(Mapping) else { panic!() };
        assert_eq!(w.prefix.len(), 2);
        assert_eq!(w.case, "causal edge");
        let tie = run(|_, _| Some(O::Refused));
        let Outcome::Violated(w) = tie.result(Mapping) else { panic!() };
        assert_eq!(w.case, "causal edge");
    }
}

// Each entry names an independent observation from the recorder. Exercise
// every step as a missing call and as a wrong answer under each policy.
#[cfg(test)]
mod catalog {
    use super::*;
    use transit_midi_clock::checks::{
        Outcome,
        Rule::{self, *},
    };
    const TRACES: &[(Rule, &str, usize)] = &[
        (Mapping, "causal edge", 3),
        (Mapping, "delayed", 2),
        (Mapping, "long delay", 2),
        (Mapping, "queued delay", 4),
        (Ownership, "reopen", 9),
        (Ownership, "reuse", 3),
        (Ownership, "queued reopen", 4),
        (LossAnchor, "late discovery", 6),
        (LossAnchor, "after control", 5),
        (LossAnchor, "after poll", 5),
        (UnknownOrigin, "numeric coincidence", 6),
        (UnknownOrigin, "plausible mapping", 2),
        (QueryTime, "late delivery", 5),
        (Silence, "idle", 4),
        (Silence, "running", 6),
        (Silence, "stopped", 6),
        (Silence, "queued", 7),
        (Silence, "arrival stall", 6),
        (Silence, "receipt evidence", 7),
        (Watermarks, "present", 9),
        (Watermarks, "absent", 6),
        (Watermarks, "missing second", 7),
        (Watermarks, "missing first", 7),
        (Leading, "residual", 10),
        (Leading, "clean follows", 6),
    ];
    struct Probe {
        recorder: Recorder,
        trace: usize,
        pos: usize,
        target: (usize, usize),
        field: usize,
        changed: bool,
    }
    impl Adapter for Probe {
        fn reset(&mut self) {
            self.recorder.reset();
            self.trace += 1;
            self.pos = 0;
        }
        fn step(&mut self, a: Action) -> Option<O> {
            self.pos += 1;
            let mut o = self.recorder.step(a)?;
            if (self.trace, self.pos) == self.target {
                self.changed = true;
                if self.field == 0 {
                    return None;
                }
                match (&mut o, self.field) {
                    (O::Submitted { stamp, .. }, 1) => *stamp += 1,
                    (O::Submitted { receipt, .. }, 2) => *receipt += 1,
                    (O::Submitted { generation, .. }, 3) => *generation += 1,
                    (O::Opened { owner, .. }, 1) => *owner += 1,
                    (O::Anchor(n), 1) => *n += 1,
                    (O::Refused, 1) => o = O::Queued,
                    (O::Queued, 1) => o = O::Refused,
                    (O::Control { submitted, .. }, 1) => *submitted = Some(submitted.unwrap_or(5) + 1),
                    (O::RejectedControl(policy), 1) => o = O::Control { submitted: None, policy: *policy },
                    (O::View { query, .. }, 1) => *query += 1,
                    (O::View { serial, .. }, 2) => *serial += 1,
                    (O::View { last_receipt, .. }, 3) => *last_receipt += 1,
                    (O::View { counting, .. }, 4) => *counting = !*counting,
                    (O::View { stalled, .. }, 5) => *stalled = !*stalled,
                    (O::View { lost, .. }, 6) => *lost = !*lost,
                    (O::View { current, .. }, 7) => *current = !*current,
                    (O::View { rejected_arrival, .. }, 8) => *rejected_arrival = !*rejected_arrival,
                    _ => self.changed = false,
                }
            }
            Some(o)
        }
    }
    #[test]
    fn every_action_and_field() {
        for policy in [Policy::RejectMixed, Policy::StripAll] {
            for (i, &(rule, name, n)) in TRACES.iter().enumerate() {
                for pos in 1..=n {
                    for field in 0..=8 {
                        let mut driver = Probe { recorder: Recorder::new(policy), trace: 0, pos: 0, target: (i + 1, pos), field, changed: false };
                        let result = check(&mut driver);
                        assert_eq!(driver.trace, TRACES.len());
                        if !driver.changed {
                            assert!(field > 1, "{name} at {pos}");
                            break;
                        }
                        let w = match (field, result.result(rule)) {
                            (0, Outcome::Incomplete(w)) => w,
                            (1.., Outcome::Violated(w)) => w,
                            _ => panic!("{name} at {pos}, field {field}: {result:?}"),
                        };
                        assert_eq!((w.case, w.prefix.len()), (name, pos));
                        assert!(!result.passed());
                        assert_ne!(w.observed, Some(w.expected));
                    }
                }
            }
        }
    }

    struct Renumber(Recorder, u64);
    impl Adapter for Renumber {
        fn reset(&mut self) {
            self.0.reset()
        }
        fn step(&mut self, a: Action) -> Option<O> {
            let mut o = self.0.step(a)?;
            if let O::Opened { generation, .. } | O::Submitted { generation, .. } = &mut o {
                *generation = 101 + 17 * (*generation % self.1);
            }
            Some(o)
        }
    }
    #[test]
    fn allocation_is_free_but_unique() {
        for cycle in [2, 3, 4, 100] {
            let report = check(&mut Renumber(Recorder::new(Policy::RejectMixed), cycle));
            if cycle >= 4 {
                assert!(report.passed(), "{report:?}");
            } else {
                let Outcome::Violated(w) = report.result(Ownership) else { panic!() };
                assert_eq!(w.collision, Some(0));
            }
        }
    }
    struct Switch(Recorder);
    impl Adapter for Switch {
        fn reset(&mut self) {
            self.0.reset()
        }
        fn step(&mut self, a: Action) -> Option<O> {
            if let Action::Control { watermark, .. } = a
                && self.0.marked.is_none()
            {
                self.0.policy = if watermark.is_some() { Policy::RejectMixed } else { Policy::StripAll };
                self.0.marked = Some(watermark.is_some());
            }
            self.0.step(a)
        }
    }
    #[test]
    fn consistent_policy_across_inputs() {
        let report = check(&mut Switch(Recorder::new(Policy::RejectMixed)));
        assert!(matches!(report.result(Watermarks), Outcome::Violated(_)));
    }
}
