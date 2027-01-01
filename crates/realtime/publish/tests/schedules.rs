//! Explore the production protocol one sequentially consistent access at a time.
//! Each actor replays its previous observations, performs ONE new atomic
//! operation, and discards any speculative suffix. Equal observation histories
//! and memory have identical continuations.
#![forbid(unsafe_code)]
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    sync::atomic::Ordering,
};

#[allow(dead_code)]
mod protocol {
    include!("../src/protocol.rs");
    pub fn snapshot() -> Snapshot<2> {
        let s = Snapshot::new().unwrap();
        s.sequence.id.set(0);
        s.present.id.set(1);
        s.words[0].id.set(2);
        s.words[1].id.set(3);
        s.claimed.id.set(4);
        s
    }
    pub fn terminal() -> Terminal<2> {
        let t = Terminal::new().unwrap();
        t.control.id.set(0);
        t.words[0].id.set(1);
        t.words[1].id.set(2);
        t.owner.id.set(3);
        t.producer.id.set(4);
        t
    }
}
use protocol::*;

type Memory = [u64; 5];
#[derive(Clone, Default)]
struct Replay {
    memory: Memory,
    past: Vec<u64>,
    at: usize,
    step: Option<u64>,
}
thread_local! {static VM:RefCell<Replay>=RefCell::default();}
struct Word {
    id: Cell<usize>,
}
impl Word {
    const fn new(_: u64) -> Self {
        Self { id: Cell::new(usize::MAX) }
    }
    fn access(&self, order: Ordering, change: impl FnOnce(u64) -> u64) -> u64 {
        assert_eq!(order, Ordering::SeqCst);
        VM.with_borrow_mut(|r| {
            let i = r.at;
            r.at += 1;
            if let Some(&v) = r.past.get(i) {
                return v;
            }
            if r.step.is_some() {
                return 0;
            }
            let word = &mut r.memory[self.id.get()];
            let v = *word;
            *word = change(v);
            r.step = Some(v);
            v
        })
    }
    fn load(&self, o: Ordering) -> u64 {
        self.access(o, |x| x)
    }
    fn store(&self, v: u64, o: Ordering) {
        self.access(o, |_| v);
    }
    fn compare_exchange(&self, old: u64, new: u64, s: Ordering, f: Ordering) -> Result<u64, u64> {
        assert_eq!(f, s);
        let seen = self.access(s, |x| if x == old { new } else { x });
        if seen == old { Ok(seen) } else { Err(seen) }
    }
}

#[derive(Default, Hash, Clone, PartialEq, Eq)]
struct State {
    memory: Memory,
    history: [Vec<u64>; 3],
}

fn explore(actors: usize, run: impl Fn(usize) -> bool) {
    let mut stack = vec![State::default()];
    let mut seen = HashSet::new();
    while let Some(state) = stack.pop() {
        if !seen.insert(state.clone()) {
            continue;
        }
        for actor in 0..actors {
            VM.replace(Replay { memory: state.memory, past: state.history[actor].clone(), ..Replay::default() });
            let valid = run(actor);
            let r = VM.take();
            if let Some(value) = r.step {
                let mut next = state.clone();
                next.memory = r.memory;
                next.history[actor].push(value);
                stack.push(next);
            } else {
                assert!(valid, "actor {actor} history {:?} memory {:?}", state.history, state.memory);
            }
        }
    }
    println!("visited {} distinct schedule prefixes", seen.len());
}

#[test]
fn snapshot_interleavings() {
    // Read-only actors commute. Project each two-reader schedule onto the
    // writer and either reader. Each projection occurs here, including
    // every prefix where the writer stops. Readers never affect the writer.
    explore(2, |actor| {
        let s = snapshot();
        if actor == 0 {
            let Some(mut w) = Snapshot::writer(&s) else { return false };
            let a = w.publish(&[11, 12]);
            let b = w.publish_empty();
            let c = w.publish(&[31, 32]);
            return (a, b, c) == (Ok(2), Ok(4), Ok(6));
        }
        let r = s.read(2).unwrap();
        match r {
            Read::Empty(0 | 4) | Read::Value([11, 12], 2) | Read::Value([31, 32], 6) => true,
            Read::Contended => VM.with_borrow(|v| {
                let h = &v.past;
                h.first().is_some_and(|&s| s & 1 == 1 || h.last() != Some(&s))
            }),
            _ => false,
        }
    });
}

#[test]
fn ordinary_observation_during_publication() {
    explore(2, |actor| {
        let s = snapshot();
        if actor == 0 {
            let Some(mut writer) = Snapshot::writer(&s) else { return false };
            return writer.publish(&[1, 2]) == Ok(2) && writer.publish(&[3, 4]) == Ok(4) && writer.publish_empty() == Ok(6);
        }

        // Judge the call by its own sequence samples. The writer may
        // have advanced again by the time we inspect the result.
        let result = s.observe();
        VM.with_borrow(|r| {
            let expected = match r.past.as_slice() {
                [odd] if odd & 1 != 0 => Observation::Busy,
                [first, _, .., last] if first & 1 == 0 && last & 1 != 0 => Observation::Busy,
                [first, _, .., last] if first & 1 == 0 && last > first => Observation::Changed,
                [0, 0, 0] => Observation::Empty(0),
                [2, 1, 1, 2, 2] => Observation::Value([1, 2], 2),
                [4, 1, 3, 4, 4] => Observation::Value([3, 4], 4),
                [6, 0, 6] => Observation::Empty(6),
                _ => return false,
            };
            result == expected
        })
    });
}

#[cfg(feature = "test-hooks")]
#[test]
fn plain_observe_stops_at_the_copy_boundaries() {
    thread_local! { static POINTS: RefCell<Vec<(ReadPoint, usize)>> = const { RefCell::new(Vec::new()) }; }
    for words in [None, Some([7, 8])] {
        explore(1, |_| {
            let mut slot = snapshot();
            slot.set_observe_hook(Some(|point| {
                POINTS.with_borrow_mut(|log| log.push((point, VM.with_borrow(|r| r.at))));
            }));
            if let Some(value) = words {
                let Some(mut writer) = Snapshot::writer(&slot) else { return false };
                if writer.publish(&value) != Ok(2) {
                    return false;
                }
            }
            let start = VM.with_borrow(|r| r.at);
            let result = slot.observe();
            let end = if words.is_some() { 4 } else { 2 };
            POINTS.take() == [(ReadPoint::AfterEven, start + 1), (ReadPoint::BeforeValidation, start + end)]
                && result == words.map_or(Observation::Empty(0), |v| Observation::Value(v, 2))
        });
    }
}

#[cfg(feature = "test-hooks")]
#[test]
fn stop_points_bracket_exactly_the_presence_and_payload_accesses() {
    for words in [None, Some([41, 42])] {
        explore(1, |_| {
            let s = snapshot();
            let Some(mut writer) = Snapshot::writer(&s) else { return false };
            let position = || VM.with_borrow(|r| r.at);
            let start = position();
            let mut writes = Vec::new();
            let published = writer.publish_with(words.as_ref(), |point| writes.push((point, position() - start)));
            let start = position();
            let mut reads = Vec::new();
            let observed = s.observe_with(|point| reads.push((point, position() - start)));

            // Writer loads the sequence and stores odd. Reader loads even.
            // Each then touches presence and, for a value, both words.
            let copied = if words.is_some() { 3 } else { 1 };
            published == Ok(2)
                && writes == [(WritePoint::AfterOdd, 2), (WritePoint::BeforeEven, 2 + copied)]
                && reads == [(ReadPoint::AfterEven, 1), (ReadPoint::BeforeValidation, 1 + copied)]
                && observed == words.map_or(Observation::Empty(2), |v| Observation::Value(v, 2))
        });
    }
}

#[test]
fn consecutive_payloads() {
    explore(2, |actor| {
        let s = snapshot();
        if actor == 0 {
            let Some(mut w) = Snapshot::writer(&s) else { return false };
            let a = w.publish(&[11, 12]);
            let b = w.publish(&[21, 22]);
            return (a, b) == (Ok(2), Ok(4));
        }
        matches!(s.read(1), Ok(Read::Empty(0) | Read::Value([11, 12], 2) | Read::Value([21, 22], 4) | Read::Contended))
    });
}

#[test]
fn successive_reads() {
    explore(2, |actor| {
        let s = snapshot();
        if actor == 0 {
            let Some(mut w) = Snapshot::writer(&s) else { return false };
            let a = w.publish(&[11, 12]);
            let b = w.publish_empty();
            let c = w.publish(&[31, 32]);
            return (a, b, c) == (Ok(2), Ok(4), Ok(6));
        }
        let mut previous = 0;
        for _ in 0..2 {
            let sequence = match s.read(1).unwrap() {
                Read::Contended => continue,
                Read::Empty(n @ (0 | 4)) | Read::Value([11, 12], n @ 2) | Read::Value([31, 32], n @ 6) => n,
                _ => return false,
            };
            if sequence < previous {
                return false;
            }
            previous = sequence;
        }
        true
    });
}

#[test]
fn terminal_interleavings() {
    for generation in [1, 2] {
        explore(3, |actor| {
            let t = terminal();
            match actor {
                0 => {
                    let Some(mut o) = Terminal::owner(&t) else { return false };
                    let first = o.open(1);
                    let closed = o.close(1);
                    let state = t.read(1);
                    let next = o.open(2);
                    first.is_ok() && next.is_ok() && state == if closed { Outcome::Closed } else { Outcome::Won([11, 12]) }
                }
                1 => {
                    let Some(mut p) = Terminal::producer(&t) else { return false };
                    let won = p.claim(1, &[11, 12]);
                    let won2 = p.claim(2, &[21, 22]);
                    // When the first call precedes open, a later claim can
                    // legitimately win. Challenge an actual winner only.
                    let again = won && p.claim(1, &[91, 92]);
                    let r = t.read(2);
                    !(won && again) && (!won2 || r == Outcome::Won([21, 22]))
                }
                _ => match t.read(generation) {
                    Outcome::Won(x) => x == if generation == 1 { [11, 12] } else { [21, 22] },
                    _ => true,
                },
            }
        });
    }
}

#[test]
fn claim_race_and_release() {
    explore(2, |_| {
        let s = snapshot();
        let Some(mut w) = Snapshot::writer(&s) else { return VM.with_borrow(|r| r.past.first() == Some(&1)) };
        let result = w.publish(&[1, 2]);
        drop(w);
        let observed = VM.with_borrow(|vm| vm.past.clone());
        match observed.first() {
            Some(0) => matches!(result, Ok(2 | 4)) && observed.get(1).is_some_and(|s| result == Ok(s + 2)),
            _ => false,
        }
    });
}

#[test]
fn unique_terminal_roles() {
    for payload in [true, false] {
        explore(2, |_| {
            let t = terminal();
            let acquired = if payload { Terminal::producer(&t).is_some() } else { Terminal::owner(&t).is_some() };
            // A winner sees the free flag, then releases a held flag.
            // A loser sees a held flag and must not release it.
            VM.with_borrow(|r| matches!((acquired, r.past.as_slice()), (true, [0, 1]) | (false, [1])))
        });
    }
}

#[test]
fn exhaustion_at_last_three_publications() {
    // Translate the three-bit sequence range to the last eight u64 values.
    VM.replace(Replay { memory: [u64::MAX - 7, 0, 0, 0, 0], ..Replay::default() });
    for _ in 0..32 {
        VM.with_borrow_mut(|v| v.at = 0);
        let s = snapshot();
        let mut w = Snapshot::writer(&s);
        let results = w.as_mut().map(|w| [w.publish(&[1, 2]), w.publish_empty(), w.publish(&[3, 4]), w.publish_empty()]);
        drop(w);
        let r = s.read(1);
        if !VM.with_borrow_mut(|v| {
            if let Some(old) = v.step.take() {
                v.past.push(old);
                true
            } else {
                false
            }
        }) {
            assert_eq!(results, Some([Ok(u64::MAX - 5), Ok(u64::MAX - 3), Ok(u64::MAX - 1), Err(Exhausted)]));
            assert_eq!(r, Ok(Read::Value([3, 4], u64::MAX - 1)));
            return;
        }
    }
    panic!("excess work")
}
