#![cfg(all(target_has_atomic = "64", any(target_arch = "x86_64", target_arch = "aarch64")))]
use std::sync::mpsc::{self, TryRecvError};
use transit_audio_loudness::measurement::*;

fn plan(rate: u32, slot: &mut PlanSlot) -> Plan<'_> {
    Plan::prepare(rate, &Layout::new(1, &[Some(Lane::standard(Role::C).unwrap())]).unwrap(), slot).unwrap()
}
fn frame(i: u64) -> [f32; 1] {
    [((i * 7919 % 997) as f32 - 498.) * if i < 77000 { 0.0002 } else { 0.003 }]
}
fn same(a: Report, b: Report) {
    assert_eq!(a.definition(), b.definition());
    assert_eq!(a.diagnostics().analysis, b.diagnostics().analysis);
    assert_eq!(a.integrated(), b.integrated());
    assert_eq!(a.range(), b.range());
    assert_eq!(a.momentary(), b.momentary());
    assert_eq!(a.short_term(), b.short_term());
    assert_eq!(a.maximum_momentary(), b.maximum_momentary());
    assert_eq!(a.maximum_short_term(), b.maximum_short_term());
}
// Build a serial oracle for each complete tick. Check every hop against
// Programme separately so a shared publication bug cannot define the oracle.
fn serial_ticks(p: Plan<'_>, n: u64, expected: &[(Statistic<Level>, Statistic<Range>)]) -> Vec<Report> {
    let mut bank = LiveSlot::empty();
    let mut i = [const { Word::zero() }; 37];
    let mut r = [const { Word::zero() }; 11];
    let mut live = Live::new(p, n, 9, &mut bank, &mut i, &mut r).unwrap();
    let (mut w, v) = live.split().unwrap();
    let mut ticks = vec![v.read(&mut []).unwrap()];
    let step = u64::from(p.rate() / 100);
    for j in 0..n {
        let progress = w.push(&frame(j)).unwrap();
        let end = j + 1;
        assert_eq!(progress.tick_closed, end.is_multiple_of(step));
        if progress.tick_closed {
            let a = v.read(&mut [0.; 37]).unwrap();
            assert_eq!(a.diagnostics().source, end);
            assert_eq!(a.diagnostics().analysis, end);
            let tick = end / step;
            if tick >= 40 {
                assert_eq!(a.momentary().value().unwrap().end, end);
            }
            if tick >= 300 {
                assert_eq!(a.short_term().value().unwrap().end, end);
            }
            let hop = (tick / 10) as usize;
            if hop == 0 {
                assert_eq!(a.integrated().reading, Reading::Incomplete);
                assert_eq!(a.range().reading, Reading::Incomplete);
            } else {
                assert_eq!((a.integrated(), a.range()), expected[hop - 1]);
            }
            ticks.push(a);
        }
    }
    ticks
}

// Checkpoints force both readers to observe every history length even
// on a single core. Between checkpoints there is no synchronization
// with the producer beyond the meter itself. Dropped endpoints release
// the peer if an assertion fails.
fn stress(w: &mut Writer<'_>, v: &View<'_>, n: u64, step: u64, ticks: &[Report]) {
    std::thread::scope(|scope| {
        let mut peers = Vec::new();
        for _ in 0..2 {
            let (request, rx) = mpsc::channel::<u64>();
            let (ack, reply) = mpsc::channel();
            peers.push((request, reply));
            scope.spawn(move || {
                let mut tmp = [0.; 37];
                let mut last = 0;
                let mut seen = 0;
                loop {
                    let checkpoint = match rx.try_recv() {
                        Ok(end) => Some(end),
                        Err(TryRecvError::Empty) => None,
                        Err(TryRecvError::Disconnected) => break,
                    };
                    let report = match v.read(&mut tmp) {
                        Ok(report) => report,
                        Err(Error::Changed) if checkpoint.is_none() => continue,
                        other => panic!("{other:?}"),
                    };
                    let end = report.diagnostics().source;
                    assert!(end >= last);
                    assert_eq!(end % step, 0);
                    assert_eq!(report, ticks[(end / step) as usize]);
                    last = end;
                    if let Some(goal) = checkpoint {
                        assert_eq!(end, goal);
                        assert_eq!(end / (10 * step), seen);
                        seen += 1;
                        ack.send(()).unwrap();
                    }
                }
                assert_eq!(seen, 41);
                assert_eq!(last, 400 * step);
            });
        }
        let checkpoint = |end| {
            for (tx, _) in &peers {
                tx.send(end).unwrap();
            }
            for (_, rx) in &peers {
                rx.recv().unwrap();
            }
        };
        checkpoint(0);
        for j in 0..n {
            w.push(&frame(j)).unwrap();
            if (j + 1) % (10 * step) == 5 * step && j + 1 > 10 * step {
                checkpoint(j + 1);
            }
        }
        // The last partial tick must leave the last full tick readable.
        checkpoint(400 * step);
    });
}

#[test]
fn concurrent_and_final() {
    for rate in [44100, 48000] {
        let mut s = PlanSlot::empty();
        let p = plan(rate, &mut s);
        let n = u64::from(rate) * 4 + 9;
        // A louder section can evict earlier survivors. Compare the whole
        // statistic at every possible hop with independently finished cuts.
        let expected: Vec<_> = (1..=40)
            .map(|hop| {
                let count = hop * u64::from(rate / 10);
                let mut os = ProgrammeSlot::empty();
                let mut oi = [0.; 37];
                let mut or = [0.; 11];
                let mut off = Programme::new(p, count, Policy::CompleteWindows, &mut os, &mut oi, &mut or).unwrap();
                for j in 0..count {
                    off.push(&frame(j)).unwrap();
                }
                let z = off.finish().unwrap();
                (z.integrated(), z.range())
            })
            .collect();
        assert!(expected.iter().any(|(i, _)| i.kept < i.candidates));
        let ticks = serial_ticks(p, n, &expected);
        let mut bank = LiveSlot::empty();
        let mut i = [const { Word::zero() }; 37];
        let mut r = [const { Word::zero() }; 11];
        let mut live = Live::new(p, n, 9, &mut bank, &mut i, &mut r).unwrap();
        let mut scratch = [0.; 37];
        let snap = {
            let (mut w, v) = live.split().unwrap();
            assert_eq!(v.read(&mut []).unwrap().integrated().reading, Reading::Incomplete);
            stress(&mut w, &v, n, u64::from(rate / 100), &ticks);
            assert_eq!(v.read(&mut scratch[..36]), Err(Error::Capacity));
            let before = v.read(&mut scratch).unwrap();
            assert_eq!(before.diagnostics().reached_at, None);
            for _ in 0..2 {
                assert_eq!(w.push(&[]), Err(Error::Capacity))
            }
            let a = v.read(&mut scratch).unwrap();
            assert!(!a.is_final());
            assert_eq!(a.diagnostics().source, n - 9);
            assert_eq!(a.diagnostics().reached_at, Some(n));
            same(a, before);
            a
        };
        assert_eq!(live.finish(&mut []), Err(Error::Capacity));
        let report = live.finish(&mut scratch).unwrap();
        assert_eq!(report.diagnostics().source, n);
        assert_eq!(report.diagnostics().reached_at, Some(n));
        assert!(report.is_final());
        assert_eq!(live.report(), Ok(report));
        assert!(matches!(live.split(), Err(Error::Finished)));
        for (a, len) in [(snap, n - 9), (report, n)] {
            let mut os = ProgrammeSlot::empty();
            let mut oi = [0.; 37];
            let mut or = [0.; 11];
            let mut off = Programme::new(p, n, Policy::CompleteWindows, &mut os, &mut oi, &mut or).unwrap();
            for j in 0..len {
                off.push(&frame(j)).unwrap();
            }
            same(a, off.finish().unwrap());
        }
        live.reset(10);
        let (mut w, v) = live.split().unwrap();
        let fresh = v.read(&mut []).unwrap().diagnostics();
        assert_eq!(fresh.run_id, Some(10));
        assert_eq!(fresh.reached_at, None);
        assert_eq!(w.diagnostics(), fresh);
        for _ in 0..rate * 4 / 10 {
            w.push(&[0.]).unwrap();
        }
        let saved = v.read(&mut [0.]).unwrap();
        assert_eq!(saved.integrated().reading, Reading::NoSignal);
        assert_eq!(w.push(&[f32::NAN]), Err(Error::Nonfinite));
        assert_eq!(v.read(&mut []), Err(Error::Invalid));
        assert_eq!(w.push(&[]), Err(Error::Invalid));
        assert_eq!(live.finish(&mut scratch), Err(Error::Invalid));
        assert_eq!(snap.diagnostics().run_id, Some(9));
        assert_eq!(saved.diagnostics().fault, None);
        live.reset(11);
        let (mut w, v) = live.split().unwrap();
        for _ in 0..rate * 4 / 10 {
            w.push(&[0.5]).unwrap();
        }
        let prior = v.read(&mut [0.]).unwrap();
        assert_eq!(w.push(&[]), Err(Error::Width));
        let fault = w.diagnostics().fault.unwrap();
        assert_eq!(fault.reason, Error::Width);
        assert_eq!(fault.source, Some(prior.diagnostics().source));
        assert_eq!(fault.lane, None);
        assert_eq!(v.read(&mut []), Err(Error::Invalid));
        assert_eq!(w.push(&[0.]), Err(Error::Invalid));
        assert_eq!(live.diagnostics().fault, Some(fault));
        assert_eq!(prior.diagnostics().fault, None);
    }
}
#[test]
fn sizing_and_zero() {
    let mut s = PlanSlot::empty();
    let p = plan(48000, &mut s);
    let max = 48000 * 86400u64;
    let req = Live::requirements(p, max).unwrap();
    assert_eq!(req.integrated.count * 8 + req.range.count * 8, 13823744);
    assert_eq!(req.scratch.count * 8, 6911976);
    assert!(req.slot.element_bytes <= 112 * 1024);
    assert!(matches!(Live::requirements(p, max + 1), Err(Error::Capacity)));
    let mut bank = LiveSlot::empty();
    assert!(matches!(Live::new(p, 19200, 0, &mut bank, &mut [], &mut []), Err(Error::Capacity)));
    let mut live = Live::new(p, 0, 1, &mut bank, &mut [], &mut []).unwrap();
    let (mut w, v) = live.split().unwrap();
    assert_eq!(w.push(&[]), Err(Error::Capacity));
    assert_eq!(v.read(&mut []).unwrap().diagnostics().reached_at, Some(0));
    assert_eq!(live.finish(&mut []), Err(Error::Empty));
}
