#![cfg(feature = "test-hooks")]
#![forbid(unsafe_code)]

use std::{sync::mpsc::channel, time::Duration};
use transit_realtime_publish::*;

#[test]
fn plain_observe_can_be_overtaken_at_either_point() {
    use std::sync::mpsc::{Receiver, Sender};
    struct Gate {
        point: ReadPoint,
        start: Sender<()>,
        done: Receiver<()>,
    }
    thread_local! { static GATE: std::cell::OnceCell<Gate> = const { std::cell::OnceCell::new() }; }
    const TIMEOUT: Duration = Duration::from_secs(10);
    fn stop(point: ReadPoint) {
        GATE.with(|gate| {
            let gate = gate.get().unwrap();
            if point == gate.point {
                gate.start.send(()).unwrap();
                gate.done.recv_timeout(TIMEOUT).unwrap();
            }
        });
    }

    for point in [ReadPoint::AfterEven, ReadPoint::BeforeValidation] {
        let mut fixture = Snapshot::<12>::new().unwrap();
        fixture.set_observe_hook(Some(stop));
        let slot = &fixture;
        let mut writer = Snapshot::writer(slot).unwrap();
        std::thread::scope(|scope| {
            let (start, ready) = channel();
            let (finish, done) = channel();
            // A fresh reader owns the gate, even on unwind.
            scope.spawn(move || {
                GATE.with(|g| assert!(g.set(Gate { point, start, done }).is_ok()));
                for _ in 0..16 {
                    assert_eq!(slot.observe(), Observation::Changed);
                }
            });
            for i in 1..=16 {
                ready.recv_timeout(TIMEOUT).unwrap();
                writer.publish(&[i; 12]).unwrap();
                finish.send(()).unwrap();
            }
        });
        drop(writer);
        fixture.set_observe_hook(None);
        assert_eq!(fixture.observe(), Observation::Value([16; 12], 32));
    }
}

#[test]
fn two_configured_slots_keep_their_own_ordered_callbacks() {
    thread_local! { static LOG: std::cell::RefCell<Vec<(u8, ReadPoint)>> = const { std::cell::RefCell::new(Vec::new()) }; }
    let mut a = Snapshot::<1>::new().unwrap();
    let mut b = Snapshot::<1>::new().unwrap();
    a.set_observe_hook(Some(|point| LOG.with_borrow_mut(|log| log.push((1, point)))));
    b.set_observe_hook(Some(|point| LOG.with_borrow_mut(|log| log.push((2, point)))));
    Snapshot::writer(&b).unwrap().publish(&[5]).unwrap();
    assert_eq!(a.observe(), Observation::Empty(0));
    assert_eq!(b.observe(), Observation::Value([5], 2));
    a.set_observe_hook(None);
    assert_eq!(a.observe(), Observation::Empty(0));
    assert_eq!(b.observe(), Observation::Value([5], 2));
    use ReadPoint::{AfterEven, BeforeValidation};
    assert_eq!(LOG.take(), [(1, AfterEven), (1, BeforeValidation), (2, AfterEven), (2, BeforeValidation), (2, AfterEven), (2, BeforeValidation)]);
}

#[test]
fn fixture_hook_is_local_and_exclusive_to_plain_even_observations() {
    let mut slot = const { Snapshot::<1>::new().unwrap() };
    let other = Snapshot::<1>::new().unwrap();
    slot.set_observe_hook(Some(|_| panic!("plain read stopped")));
    assert_eq!(other.observe(), Observation::Empty(0));
    assert_eq!(slot.read(1), Ok(Read::Empty(0)));
    let mut seen = Vec::new();
    assert_eq!(slot.observe_with(|p| seen.push(p)), Observation::Empty(0));
    assert_eq!(seen, [ReadPoint::AfterEven, ReadPoint::BeforeValidation]);
    {
        let mut writer = Snapshot::writer(&slot).unwrap();
        writer.publish_with(Some(&[7]), |_| assert_eq!(slot.observe(), Observation::Busy)).unwrap();
        assert!(std::panic::catch_unwind(|| slot.observe()).is_err());
        assert_eq!(writer.publish(&[8]), Ok(4));
    }
    slot.set_observe_hook(None);
    assert_eq!(slot.observe(), Observation::Value([8], 4));
}

#[test]
fn odd_at_entry_and_validation() {
    let slot = Snapshot::<2>::new().unwrap();
    let mut w = Snapshot::writer(&slot).unwrap();
    for stop in [WritePoint::AfterOdd, WritePoint::BeforeEven] {
        for update in [Some(&[1, 2]), None] {
            std::thread::scope(|scope| {
                let (start, go) = channel();
                let (held, ready) = channel();
                let (release, done) = channel();
                let writer = &mut w;
                let timeout = Duration::from_secs(10);
                scope.spawn(move || {
                    go.recv_timeout(timeout).unwrap();
                    let mut seen = Vec::new();
                    writer
                        .publish_with(update, |p| {
                            seen.push(p);
                            if p == stop {
                                held.send(()).unwrap();
                                done.recv_timeout(timeout).unwrap();
                            }
                        })
                        .unwrap();
                    assert_eq!(seen, [WritePoint::AfterOdd, WritePoint::BeforeEven]);
                });
                let observed = slot.observe_with(|p| {
                    if p == ReadPoint::BeforeValidation {
                        start.send(()).unwrap();
                        ready.recv_timeout(timeout).unwrap();
                    }
                });
                assert_eq!(observed, Observation::Busy);
                assert_eq!(slot.observe_with(|_| panic!("odd must skip hooks")), Observation::Busy);
                assert_eq!(slot.read(16), Ok(Read::Contended));
                release.send(()).unwrap();
            });
        }
    }
}

#[test]
fn completed_updates_discard_presence_and_payload() {
    let slot = Snapshot::<2>::new().unwrap();
    let mut writer = Snapshot::writer(&slot).unwrap();
    for point in [ReadPoint::AfterEven, ReadPoint::BeforeValidation] {
        for i in 0..16 {
            let mut seen = Vec::new();
            let result = slot.observe_with(|p| {
                seen.push(p);
                if p == point {
                    if i % 2 == 0 {
                        writer.publish(&[i, i + 1]).unwrap();
                    } else {
                        writer.publish_empty().unwrap();
                    }
                }
            });
            assert_eq!(seen, [ReadPoint::AfterEven, ReadPoint::BeforeValidation]);
            assert_eq!(result, Observation::Changed);
        }
    }
    assert_eq!(slot.observe(), Observation::Empty(64));
}

#[test]
fn unwinding_cannot_make_a_partial_slot_readable() {
    for stop in [WritePoint::AfterOdd, WritePoint::BeforeEven] {
        let slot = Snapshot::<1>::new().unwrap();
        let result = std::panic::catch_unwind(|| {
            let mut writer = Snapshot::writer(&slot).unwrap();
            writer.publish_with(Some(&[3]), |p| assert_ne!(p, stop)).unwrap();
        });
        assert!(result.is_err());
        assert_eq!(Snapshot::writer(&slot).unwrap().publish_empty(), Err(Exhausted));
        assert_eq!(slot.observe(), Observation::Busy);
    }
}
