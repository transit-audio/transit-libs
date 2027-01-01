#![cfg(feature = "test-hooks")]
#![forbid(unsafe_code)]

use std::{sync::mpsc::channel, time::Duration};
use transit_realtime_publish::*;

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
