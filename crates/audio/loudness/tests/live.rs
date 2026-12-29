#![cfg(all(target_has_atomic = "64", any(target_arch = "x86_64", target_arch = "aarch64")))]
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
        let mut bank = LiveSlot::empty();
        let mut i = [const { Word::zero() }; 37];
        let mut r = [const { Word::zero() }; 11];
        let mut live = Live::new(p, n, 9, &mut bank, &mut i, &mut r).unwrap();
        let mut scratch = [0.; 37];
        let snap = {
            let (mut w, v) = live.split().unwrap();
            assert_eq!(v.read(&mut []).unwrap().integrated().reading, Reading::Incomplete);
            std::thread::scope(|scope| {
                for _ in 0..2 {
                    scope.spawn(|| {
                        let mut last = 0;
                        let mut tmp = [0.; 37];
                        for _ in 0..500 {
                            match v.read(&mut tmp) {
                                Ok(a) => {
                                    let d = a.diagnostics();
                                    assert_eq!(d.run_id, Some(9));
                                    assert!(d.source >= last);
                                    assert_eq!(d.source % u64::from(rate / 100), 0);
                                    let hop = (d.source / u64::from(rate / 10)) as usize;
                                    if hop == 0 {
                                        assert_eq!(a.integrated().reading, Reading::Incomplete);
                                        assert_eq!(a.range().reading, Reading::Incomplete);
                                    } else {
                                        assert_eq!((a.integrated(), a.range()), expected[hop - 1]);
                                    }
                                    last = d.source;
                                }
                                Err(Error::Changed) => (),
                                x => panic!("{x:?}"),
                            }
                        }
                    });
                }
                for j in 0..n {
                    w.push(&frame(j)).unwrap();
                }
            });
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
        assert_eq!(v.read(&mut []).unwrap().diagnostics().run_id, Some(10));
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
