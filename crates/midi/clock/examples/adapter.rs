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
    clock: u64,
    queued: Option<Action>,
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
            clock: 0,
            queued: None,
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
                if self.owner.is_some_and(|old| old != owner) {
                    return Some(O::Refused);
                }
                self.source.reopen(generation, self.receipt).ok()?;
                self.owner = Some(owner);
                self.receipt = 0;
                self.clock = 0;
                self.queued = None;
                self.marked = None;
                self.rejected = false;
                O::Opened { owner, generation: self.source.cadence().generation() }
            }
            Action::Clock { generation, device_ns, receipt, unrelated, residual_ns, queued } => {
                if unrelated || generation != g {
                    return Some(O::Refused);
                }
                if queued {
                    self.queued = Some(Action::Clock { generation, device_ns, receipt, unrelated, residual_ns, queued: false });
                    return Some(O::Queued);
                }
                let stamp = device_ns.checked_sub(1_000_000_000)?.checked_add(residual_ns)?;
                let serial = self.source.cadence().serial().unwrap_or(0) + 1;
                self.source.ingest(generation, self.ordinal, receipt, Input::Clock { serial, stamp_ns: stamp }).ok()?;
                self.receipt = receipt;
                self.clock = receipt;
                self.rejected |= self.source.cadence().future_stamp();
                O::Submitted { generation, stamp, receipt }
            }
            Action::Loss { .. } => {
                let anchor = self.receipt;
                self.source.ingest_untimed_loss(g, self.ordinal, anchor, Loss::PulsesOnly).ok()?;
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
                self.source.ingest(g, self.ordinal, receipt, Input::Control { message, watermark: submitted }).ok()?;
                self.receipt = receipt;
                O::Control { submitted, policy }
            }
            Action::Drain(query) => {
                if let Some(a) = self.queued.take() {
                    self.step(a)?;
                }
                let stalled = self.source.poll(g, query).ok()?.is_some();
                let s = self.source.cadence();
                O::View {
                    query,
                    serial: s.serial()?,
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
        assert_eq!(w.case, "delayed");
        let tie = run(|_, _| Some(O::Refused));
        let Outcome::Violated(w) = tie.result(Watermarks) else { panic!() };
        assert_eq!(w.case, "present");
    }
}
