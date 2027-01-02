//! Scripted checks for a consumer's recording shim. See the adapter example.
use crate::wire::Message;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Rule {
    Mapping,
    Ownership,
    LossAnchor,
    UnknownOrigin,
    QueryTime,
    Silence,
    Watermarks,
    Leading,
}

/// All times in ns. The device clock reads 1 s ahead of the receipt clock.
/// An unrelated clock has no mapping. Generation tokens are requested by Open.
/// Queue Clock until the next Drain, submitting it before polling that instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Open { owner: u64, generation: u64 },
    Clock { generation: u64, device_ns: u64, receipt: u64, unrelated: bool, residual_ns: u64, queued: bool },
    Control { message: Message, receipt: u64, watermark: Option<u64> },
    Loss { discovered: u64 },
    Drain(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    RejectMixed,
    StripAll,
}

/// Actual arguments and results. A refusal means no submission or state change.
/// A Drain reports the poll after any queued Clock, and the query at that instant.
/// rejected_arrival indicates a new leading stamp since the previous drain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Observation {
    Opened { owner: u64, generation: u64 },
    Refused,
    Queued,
    Submitted { generation: u64, stamp: u64, receipt: u64 },
    Control { submitted: Option<u64>, policy: Policy },
    RejectedControl(Policy),
    Anchor(u64),
    View { query: u64, serial: u64, last_receipt: u64, counting: bool, stalled: bool, lost: bool, current: bool, rejected_arrival: bool },
}

pub trait Adapter {
    /// Isolate the next trace. Use Settings::new(12, 1_250_000, None).
    fn reset(&mut self);
    /// Return None for a missing observation or operation.
    fn step(&mut self, action: Action) -> Option<Observation>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Witness {
    pub case: &'static str,
    pub prefix: &'static [Action],
    pub expected: Observation,
    pub observed: Option<Observation>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Held,
    Violated(Witness),
    Incomplete(Witness),
}

#[derive(Debug)]
pub struct Report {
    results: [Outcome; 8],
    /// Declared policy on the first control in the watermark checks.
    pub policy: Option<Policy>,
}
impl Report {
    pub fn result(&self, rule: Rule) -> Outcome {
        self.results[rule as usize]
    }
    pub fn passed(&self) -> bool {
        self.results.iter().all(|r| *r == Outcome::Held)
    }
}

const S: u64 = 1_000_000_000;
const P: u64 = 20_000_000;
const END: u64 = 25 * P + 1;
const OPEN: Action = Action::Open { owner: 7, generation: 11 };
const START: Action = Action::Control { message: Message::Start, receipt: 0, watermark: None };
const STOP: Action = Action::Control { message: Message::Stop, receipt: P, watermark: None };
const fn clock(t: u64) -> Action {
    Action::Clock { generation: 11, device_ns: S + t, receipt: t, unrelated: false, residual_ns: 0, queued: false }
}
const A: Action = clock(0);
const B: Action = clock(P);
const D: Action = Action::Drain(END);
const fn view(
    query: u64,
    serial: u64,
    last_receipt: u64,
    counting: bool,
    stalled: bool,
    lost: bool,
    current: bool,
    rejected_arrival: bool,
) -> Observation {
    Observation::View { query, serial, last_receipt, counting, stalled, lost, current, rejected_arrival }
}
struct Case(Rule, &'static str, &'static [Action], &'static [Observation]);
use Rule::*;
static CASES: &[Case] = &[
    Case(
        Mapping,
        "delayed",
        &[OPEN, Action::Clock { generation: 11, device_ns: S + 1, receipt: P, unrelated: false, residual_ns: 0, queued: false }],
        &[],
    ),
    Case(
        Mapping,
        "causal edge",
        &[OPEN, A, Action::Clock { generation: 11, device_ns: S + P - 1, receipt: P, unrelated: false, residual_ns: 0, queued: false }],
        &[],
    ),
    Case(
        Ownership,
        "reopen",
        &[
            OPEN,
            Action::Open { owner: 7, generation: 12 },
            Action::Open { owner: 7, generation: 13 },
            A,
            Action::Open { owner: 8, generation: 14 },
            Action::Clock { generation: 13, device_ns: S, receipt: 0, unrelated: false, residual_ns: 0, queued: false },
        ],
        &[],
    ),
    Case(LossAnchor, "late discovery", &[OPEN, B, Action::Loss { discovered: 4 * P }, clock(2 * P)], &[]),
    Case(LossAnchor, "after control", &[OPEN, A, STOP, Action::Loss { discovered: 4 * P }, clock(2 * P)], &[]),
    Case(
        UnknownOrigin,
        "numeric coincidence",
        &[OPEN, Action::Clock { generation: 11, device_ns: P, receipt: P, unrelated: true, residual_ns: 0, queued: false }, B],
        &[],
    ),
    Case(
        QueryTime,
        "late delivery",
        &[
            OPEN,
            A,
            B,
            Action::Clock { generation: 11, device_ns: S + 2 * P, receipt: 27 * P, unrelated: false, residual_ns: 0, queued: false },
            Action::Drain(27 * P),
        ],
        &[view(27 * P, 3, 27 * P, false, false, true, false, false)],
    ),
    Case(Silence, "idle", &[OPEN, A, B, D], &[view(END, 2, P, false, false, true, false, false)]),
    Case(
        Silence,
        "running",
        &[OPEN, START, A, B, Action::Drain(END - 1), D],
        &[view(END - 1, 2, P, true, false, false, true, false), view(END, 2, P, false, true, true, false, false)],
    ),
    Case(Silence, "stopped", &[OPEN, START, A, B, STOP, D], &[view(END, 2, P, false, false, true, false, false)]),
    Case(
        Silence,
        "queued",
        &[
            OPEN,
            START,
            A,
            B,
            Action::Clock { generation: 11, device_ns: S + 2 * P, receipt: 2 * P, unrelated: false, residual_ns: 0, queued: true },
            D,
        ],
        &[view(END, 3, 2 * P, true, false, false, true, false)],
    ),
    Case(Watermarks, "present", &[OPEN, MARK, A, B, MARK_STOP], &[]),
    Case(Watermarks, "absent", &[OPEN, START, A, B, STOP], &[]),
    Case(Watermarks, "missing second", &[OPEN, MARK, A, B, STOP], &[]),
    Case(Watermarks, "missing first", &[OPEN, START, A, B, MARK_STOP], &[]),
    Case(
        Leading,
        "residual",
        &[OPEN, START, A, B, lead(2 * P), Action::Drain(2 * P), Action::Drain(3 * P), lead(24 * P), lead(END), D],
        &[
            view(2 * P, 3, 2 * P, true, false, false, false, true),
            view(3 * P, 3, 2 * P, true, false, false, false, false),
            view(END, 5, END, true, false, true, false, true),
        ],
    ),
];
const MARK: Action = Action::Control { message: Message::Start, receipt: 0, watermark: Some(0) };
const MARK_STOP: Action = Action::Control { message: Message::Stop, receipt: P, watermark: Some(2) };
const fn lead(t: u64) -> Action {
    Action::Clock { generation: 11, device_ns: S + t, receipt: t, unrelated: false, residual_ns: 1, queued: false }
}

/// Run every trace, retaining the shortest failure prefix per rule.
pub fn check(adapter: &mut impl Adapter) -> Report {
    use Observation as O;
    let mut report = Report { results: [Outcome::Held; 8], policy: None };
    for &Case(rule, case, actions, views) in CASES {
        adapter.reset();
        let mut queries = views.iter();
        let mut marked = None;
        for (i, &action) in actions.iter().enumerate() {
            let observed = adapter.step(action);
            let expected = match action {
                Action::Open { owner: 7, generation } => O::Opened { owner: 7, generation },
                Action::Open { .. } | Action::Clock { unrelated: true, .. } => O::Refused,
                Action::Clock { queued: true, .. } => O::Queued,
                Action::Clock { generation: 11, .. } if rule == Ownership => O::Refused,
                Action::Clock { generation, device_ns, receipt, residual_ns, .. } => {
                    O::Submitted { generation, stamp: device_ns - S + residual_ns, receipt }
                }
                Action::Loss { .. } => O::Anchor(P),
                Action::Drain(_) => *queries.next().unwrap(),
                Action::Control { watermark, .. } => {
                    let policy = match observed {
                        Some(O::Control { policy, .. } | O::RejectedControl(policy)) if rule == Watermarks => *report.policy.get_or_insert(policy),
                        Some(O::Control { policy, .. } | O::RejectedControl(policy)) => policy,
                        _ => Policy::RejectMixed,
                    };
                    if policy == Policy::StripAll {
                        O::Control { submitted: None, policy }
                    } else if *marked.get_or_insert(watermark.is_some()) != watermark.is_some() {
                        O::RejectedControl(policy)
                    } else {
                        O::Control { submitted: watermark, policy }
                    }
                }
            };
            if observed != Some(expected) {
                let slot = &mut report.results[rule as usize];
                let w = Witness { case, prefix: &actions[..=i], expected, observed };
                if match *slot {
                    Outcome::Held => true,
                    Outcome::Violated(old) | Outcome::Incomplete(old) => i + 1 < old.prefix.len(),
                } {
                    *slot = if observed.is_none() { Outcome::Incomplete(w) } else { Outcome::Violated(w) };
                }
                break;
            }
        }
    }
    report
}
