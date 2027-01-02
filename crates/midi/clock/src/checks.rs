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
/// An unrelated clock has no mapping. Open requests a fresh logical token.
/// Refuse reuse and competing owners. Reopen at the last receipt or poll,
/// discarding queued input. Inject residual_ns after the final causal guard.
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
/// Report real generation IDs. Anchor is the argument to an accepted loss.
/// counting excludes suspended counts. stalled includes arrivals and polls.
/// rejected_arrival indicates any new leading stamp. Accumulate both flags
/// since drain or open. Before the first Clock serial and last_receipt are zero.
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
    /// For a fresh Open, the requested token is illustrative. Any unused value suffices.
    pub expected: Observation,
    /// Index of the Open whose real generation was incorrectly reused.
    pub collision: Option<usize>,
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
const fn stamp(t: u64, receipt: u64, queued: bool) -> Action {
    Action::Clock { generation: 11, device_ns: S + t, receipt, unrelated: false, residual_ns: 0, queued }
}
const fn foreign(device_ns: u64) -> Action {
    Action::Clock { generation: 11, device_ns, receipt: P, unrelated: true, residual_ns: 0, queued: false }
}
const fn open(generation: u64) -> Action {
    Action::Open { owner: 7, generation }
}
const fn ctrl(message: Message, watermark: Option<u64>) -> Action {
    Action::Control { message, receipt: P, watermark }
}
const LOSS: Action = Action::Loss { discovered: 4 * P };
const fn idle(serial: u64, receipt: u64, query: u64, current: bool) -> Observation {
    view(query, serial, receipt, false, false, false, current, false)
}
static CASES: &[Case] = &[
    Case(Mapping, "causal edge", &[OPEN, A, stamp(P - 1, P, false)], &[]),
    Case(Mapping, "delayed", &[OPEN, stamp(1, P, false)], &[]),
    Case(Mapping, "long delay", &[OPEN, stamp(P, 2 * S, false)], &[]),
    // Substitution of the receipt changes the second interval from P to 2P.
    Case(Mapping, "queued delay", &[OPEN, A, stamp(P, 2 * P, true), D], &[view(END, 2, 2 * P, false, false, true, false, false)]),
    Case(
        Ownership,
        "reopen",
        &[
            OPEN,
            open(12),
            open(13),
            A,
            Action::Clock { generation: 12, device_ns: S, receipt: 0, unrelated: false, residual_ns: 0, queued: false },
            Action::Clock { generation: 13, device_ns: S, receipt: 0, unrelated: false, residual_ns: 0, queued: false },
            Action::Open { owner: 8, generation: 14 },
            Action::Drain(P),
            open(14),
        ],
        &[idle(1, 0, P, false)],
    ),
    Case(Ownership, "reuse", &[OPEN, open(12), OPEN], &[]),
    Case(Ownership, "queued reopen", &[OPEN, stamp(P, P, true), open(12), Action::Drain(P)], &[idle(0, 0, P, false)]),
    Case(LossAnchor, "late discovery", &[OPEN, A, B, LOSS, clock(2 * P), Action::Drain(2 * P)], &[idle(3, 2 * P, 2 * P, false)]),
    Case(LossAnchor, "after control", &[OPEN, A, STOP, LOSS, clock(2 * P)], &[]),
    Case(LossAnchor, "after poll", &[OPEN, stamp(1, P, false), Action::Drain(2 * P), LOSS, clock(3 * P)], &[idle(1, P, 2 * P, false)]),
    Case(
        UnknownOrigin,
        "numeric coincidence",
        &[OPEN, A, foreign(P), Action::Drain(P), B, Action::Drain(P)],
        &[idle(1, 0, P, false), idle(2, P, P, true)],
    ),
    Case(UnknownOrigin, "plausible mapping", &[OPEN, foreign(S + P)], &[]),
    Case(
        QueryTime,
        "late delivery",
        &[OPEN, A, B, stamp(2 * P, 27 * P, false), Action::Drain(27 * P + 1)],
        &[view(27 * P + 1, 3, 27 * P, false, false, true, false, false)],
    ),
    Case(Silence, "idle", &[OPEN, A, B, D], &[view(END, 2, P, false, false, true, false, false)]),
    Case(
        Silence,
        "running",
        &[OPEN, START, A, B, Action::Drain(END - 1), D],
        &[view(END - 1, 2, P, true, false, false, true, false), view(END, 2, P, false, true, true, false, false)],
    ),
    Case(
        Silence,
        "stopped",
        &[OPEN, START, A, B, Action::Control { message: Message::Stop, receipt: 2 * P, watermark: None }, D],
        &[view(END, 2, P, false, false, true, false, false)],
    ),
    Case(
        Silence,
        "queued",
        &[OPEN, START, A, B, stamp(2 * P, 2 * P, true), stamp(3 * P, 3 * P, true), D],
        &[view(END, 4, 3 * P, true, false, false, true, false)],
    ),
    Case(
        Silence,
        "arrival stall",
        &[OPEN, START, A, B, clock(30 * P), Action::Drain(30 * P)],
        &[view(30 * P, 3, 30 * P, true, true, true, false, false)],
    ),
    Case(
        Silence,
        "receipt evidence",
        &[OPEN, A, stamp(P, 2 * P, false), Action::Drain(2 * P), lead(3 * P), Action::Drain(3 * P), Action::Drain(4 * P)],
        &[idle(2, 2 * P, 2 * P, true), view(3 * P, 3, 3 * P, false, false, false, false, true), idle(3, 3 * P, 4 * P, false)],
    ),
    Case(
        Watermarks,
        "present",
        &[
            OPEN,
            MARK,
            A,
            B,
            MARK_STOP,
            ctrl(Message::Position(crate::wire::SongPosition::new(7).unwrap()), Some(2)),
            ctrl(Message::Continue, Some(2)),
            clock(2 * P),
            Action::Drain(2 * P),
        ],
        &[view(2 * P, 3, 2 * P, true, false, false, false, false)],
    ),
    Case(Watermarks, "absent", &[OPEN, START, A, B, STOP, Action::Drain(P)], &[idle(2, P, P, true)]),
    Case(Watermarks, "missing second", &[OPEN, MARK, A, B, STOP, MARK_STOP, Action::Drain(P)], &[idle(2, P, P, true)]),
    Case(Watermarks, "missing first", &[OPEN, START, A, B, MARK_STOP, STOP, Action::Drain(P)], &[idle(2, P, P, true)]),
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
    Case(
        Leading,
        "clean follows",
        &[
            OPEN,
            A,
            B,
            Action::Clock { generation: 11, device_ns: S + 2 * P, receipt: 2 * P, unrelated: false, residual_ns: 2_000_000, queued: false },
            clock(3 * P),
            Action::Drain(3 * P),
        ],
        &[view(3 * P, 4, 3 * P, false, false, false, false, true)],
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
        // At most four successful opens per trace. Keep the requested
        // tokens separate from the adapter's own reported generation IDs.
        let mut opened = [None; 4];
        let mut current = None;
        let mut queries = views.iter();
        let mut marked = None;
        for (i, &action) in actions.iter().enumerate() {
            let observed = adapter.step(action);
            let mut collision = None;
            let expected = match action {
                Action::Open { owner: 7, generation } if !opened.iter().flatten().any(|&(token, _, _)| token == generation) => {
                    let real = match observed {
                        Some(O::Opened { generation: id, .. }) => id,
                        _ => generation,
                    };
                    collision = opened.iter().flatten().find_map(|&(_, id, at)| (id == real).then_some(at));
                    *opened.iter_mut().find(|x| x.is_none()).unwrap() = Some((generation, real, i));
                    current = Some((generation, real));
                    O::Opened { owner: 7, generation: if collision.is_some() { generation } else { real } }
                }
                Action::Open { .. } | Action::Clock { unrelated: true, .. } => O::Refused,
                Action::Clock { queued: true, .. } => O::Queued,
                Action::Clock { generation, .. } if current.unwrap().0 != generation => O::Refused,
                Action::Clock { device_ns, receipt, residual_ns, .. } => {
                    O::Submitted { generation: current.unwrap().1, stamp: device_ns - S + residual_ns, receipt }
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
            if collision.is_some() || observed != Some(expected) {
                let slot = &mut report.results[rule as usize];
                let w = Witness { case, collision, prefix: &actions[..=i], expected, observed };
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
