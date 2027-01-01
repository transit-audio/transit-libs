#![forbid(unsafe_code)]
use transit_realtime_publish::*;

#[test]
fn limits_clear_and_reacquire() {
    assert!(Snapshot::<0>::new().is_none());
    assert!(Terminal::<20>::new().is_none());
    let slot = Snapshot::<19>::new().unwrap();
    for invalid in [0, 17, 255] {
        assert_eq!(slot.read(invalid), Err(InvalidAttempts));
    }
    assert_eq!(slot.read(1), Ok(Read::Empty(0)));
    assert_eq!(slot.observe(), Observation::Empty(0));
    let mut writer = Snapshot::writer(&slot).unwrap();
    assert!(Snapshot::writer(&slot).is_none());
    assert_eq!(writer.publish(&[0; 19]), Ok(2));
    assert_eq!(slot.read(16), Ok(Read::Value([0; 19], 2)));
    assert_eq!(slot.observe(), Observation::Value([0; 19], 2));
    assert_eq!(writer.publish_empty(), Ok(4));
    assert_eq!(slot.read(1), Ok(Read::Empty(4)));
    assert_eq!(slot.observe(), Observation::Empty(4));
    drop(writer);
    assert_eq!(Snapshot::writer(&slot).unwrap().publish(&[u64::MAX; 19]), Ok(6));
    assert_eq!(slot.read(2), Ok(Read::Value([u64::MAX; 19], 6)));
}

#[test]
fn generations_are_never_recycled() {
    let s = Terminal::<3>::new().unwrap();
    let mut owner = Terminal::owner(&s).unwrap();
    let mut prod = Terminal::producer(&s).unwrap();
    assert!(Terminal::producer(&s).is_none() && Terminal::owner(&s).is_none());
    assert_eq!(s.read(1), Outcome::Stale);
    for g in [0, MAX_GENERATION + 1, u64::MAX] {
        assert_eq!(owner.open(g), Err(OpenError::InvalidGeneration));
        assert!(!prod.claim(g, &[0; 3]) && !owner.close(g));
    }
    owner.open(1).unwrap();
    assert_eq!(s.read(1), Outcome::Pending);
    assert_eq!(owner.open(2), Err(OpenError::Pending));
    assert!(prod.claim(1, &[42, 0, 1]));
    assert!(!prod.claim(1, &[0; 3]) && !owner.close(1));
    assert_eq!(s.read(1), Outcome::Won([42, 0, 1]));
    drop(owner);
    let mut owner = Terminal::owner(&s).unwrap();
    assert_eq!(owner.open(1), Err(OpenError::NotNewer));
    owner.open(MAX_GENERATION).unwrap();
    assert_eq!(s.read(1), Outcome::Stale);
    assert!(!prod.claim(1, &[0; 3]));
    assert!(owner.close(MAX_GENERATION));
    assert!(!prod.claim(MAX_GENERATION, &[0; 3]));
    assert_eq!(s.read(MAX_GENERATION), Outcome::Closed);
    assert_eq!(owner.open(MAX_GENERATION), Err(OpenError::NotNewer));
}

#[test]
fn concurrent_snapshots() {
    for readers in [1, 2, 4, 8] {
        let slot = Snapshot::<2>::new().unwrap();
        let start = std::sync::Barrier::new(readers + 1);
        std::thread::scope(|scope| {
            for _ in 0..readers {
                scope.spawn(|| {
                    start.wait();
                    let mut prev = 0;
                    for _ in 0..8_192 {
                        let seq = match slot.read(2).unwrap() {
                            Read::Empty(s) => {
                                assert_eq!(s % 8, 0);
                                s
                            }
                            Read::Value([x, y], s) => {
                                assert_eq!((x, y), (s, !s));
                                s
                            }
                            Read::Contended => continue,
                        };
                        assert!(seq >= prev);
                        prev = seq;
                    }
                });
            }
            let mut writer = Snapshot::writer(&slot).unwrap();
            start.wait();
            for i in 1_u64..=4_096 {
                if i % 4 == 0 {
                    writer.publish_empty().unwrap();
                } else {
                    writer.publish(&[i * 2, !(i * 2)]).unwrap();
                }
            }
        });
    }
}

#[test]
fn racing_end_and_close() {
    let s = Terminal::<2>::new().unwrap();
    let gate = std::sync::Barrier::new(2);
    let mut owner = Terminal::owner(&s).unwrap();
    let mut producer = Terminal::producer(&s).unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for g in 1..=2048 {
                gate.wait();
                let won = producer.claim(g, &[g, !g]);
                assert_eq!(s.read(g), if won { Outcome::Won([g, !g]) } else { Outcome::Closed });
                gate.wait();
            }
        });
        for g in 1..=2048 {
            owner.open(g).unwrap();
            gate.wait();
            let closed = owner.close(g);
            assert_eq!(s.read(g), if closed { Outcome::Closed } else { Outcome::Won([g, !g]) });
            gate.wait();
        }
    });
}
