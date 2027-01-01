//! Test-only. Changed includes a full same-thread replacement per attempt.
#![forbid(unsafe_code)]

#[cfg(feature = "test-hooks")]
fn main() {
    use std::hint::{black_box, spin_loop};
    use transit_realtime_publish::{Observation, ReadPoint, Snapshot, WritePoint};

    fn batch(name: &str, pause: bool, mut one: impl FnMut() -> Observation<12>, expected: Observation<12>) {
        let mut samples = [0; 513];
        for sample in &mut samples {
            let start = std::time::Instant::now();
            for _ in 0..128 {
                for _ in 0..16 {
                    assert_eq!(black_box(one()), expected);
                    if pause {
                        spin_loop();
                    }
                }
            }
            *sample = start.elapsed().as_nanos();
        }
        samples.sort_unstable();
        let ns = |i: usize| samples[i] as f64 / 128.0;
        println!("{name} pause={pause} ns/16 min {:.2} median {:.2} p99 {:.2}", ns(0), ns(256), ns(507));
    }

    let s = Snapshot::new().unwrap();
    let mut w = Snapshot::writer(&s).unwrap();
    for pause in [false, true] {
        w.publish_with(Some(&[0; 12]), |point| {
            if point == WritePoint::AfterOdd {
                batch("busy", pause, || s.observe(), Observation::Busy);
            }
        })
        .unwrap();
        batch(
            "changed+publish",
            pause,
            || {
                s.observe_with(|point| {
                    if point == ReadPoint::BeforeValidation {
                        w.publish(black_box(&[42; 12])).unwrap();
                    }
                })
            },
            Observation::Changed,
        );
    }
}

#[cfg(not(feature = "test-hooks"))]
fn main() {
    eprintln!("Enable test-hooks to run this experiment");
}
