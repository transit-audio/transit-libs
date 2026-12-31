#![cfg(feature = "arc")]
#![forbid(unsafe_code)]
use std::sync::Arc;
use transit_realtime_publish::*;
#[test]
fn shared_handles_cross_thread_lifetimes() {
    let s = Arc::new(Snapshot::<1>::new().unwrap());
    let mut w = Snapshot::writer(s.clone()).unwrap();
    assert!(Snapshot::writer(s.clone()).is_none());
    std::thread::spawn(move || w.publish(&[7]).unwrap()).join().unwrap();
    assert_eq!(Snapshot::writer(s.clone()).unwrap().publish_empty(), Ok(4));
    let t = Arc::new(Terminal::<1>::new().unwrap());
    Terminal::owner(t.clone()).unwrap().open(1).unwrap();
    let mut p = Terminal::producer(t.clone()).unwrap();
    std::thread::spawn(move || assert!(p.claim(1, &[1]))).join().unwrap();
    assert_eq!(t.read(1), Outcome::Won([1]));
}
