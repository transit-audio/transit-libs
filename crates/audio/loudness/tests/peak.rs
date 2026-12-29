use transit_audio_loudness::measurement::*;

#[test]
fn independent_full_convolutions() {
    for rate in [44100, 48000] {
        let mut storage = PeakPlanSlot::empty();
        let plan = PeakPlan::prepare(rate, 2, PeakMethod::H16, &mut storage).unwrap();
        assert_eq!(plan.delay_frames(), 17.875);
        let req = Peak::requirements(plan).unwrap();
        assert!(req.slot.element_bytes <= 12 * 1024);
        let mut slot = PeakSlot::empty();
        let mut meter = Peak::new(plan, &mut slot).unwrap();
        let mut late = vec![0.; 100];
        late.extend([-1.5, 0.875, -1.75]);
        for (samples, magnitude, db) in [
            (vec![1.], 1., 0.),
            (vec![1., 1., -1., -1.], 1.35801865988068, 2.6581147483379093),
            (late, 1.881572161399565, 5.490417577716896),
            ((0..513).map(|j| ((j * 7919 % 997) - 498) as f32 / 256.).collect(), 2.402454270997195, 7.613102598673561),
        ] {
            meter.reset();
            assert_eq!(meter.latest().unwrap().overall(), Reading::Incomplete);
            assert_eq!(meter.finish(), Err(Error::Empty));
            for &x in &samples {
                let progress = meter.push(&[0., x]).unwrap();
                assert!(progress.emitted && !progress.tick_closed && !progress.hop_closed);
            }
            let before = meter.latest().unwrap();
            assert!(!before.is_final());
            if samples.len() < 513 {
                assert!(before.overall().value().unwrap().magnitude.get() < magnitude);
            }
            let report = meter.finish().unwrap();
            assert_eq!(report.lanes()[0], Reading::NoSignal);
            assert_eq!(report.lanes()[1], report.overall());
            let v = report.overall().value().unwrap();
            assert_eq!(v.lane, 1);
            assert!((v.magnitude.get() - magnitude).abs() < 1e-14);
            assert!((v.dbtp.get() - db).abs() < 1e-11);
            assert_eq!(report.diagnostics().source, samples.len() as u64);
            assert_eq!(meter.latest(), Err(Error::Finished));
            assert_eq!(meter.report(), Ok(report));
            assert_eq!(meter.push(&[]), Err(Error::Finished));
        }
    }
}
#[test]
fn floor_ties_faults() {
    let mut storage = PeakPlanSlot::empty();
    assert!(matches!(PeakPlan::requirements(96000, 0, PeakMethod::H16), Err(Error::NotQualified)));
    assert!(matches!(PeakPlan::requirements(48000, 17, PeakMethod::H16), Err(Error::Width)));
    let plan = PeakPlan::prepare(48000, 2, PeakMethod::H16, &mut storage).unwrap();
    let mut slot = PeakSlot::empty();
    let mut meter = Peak::new(plan, &mut slot).unwrap();
    let floor = f32::from_bits(27 << 23);
    for x in [0., f32::from_bits(1), floor.next_down(), floor, floor.next_up(), f32::MAX] {
        meter.reset();
        meter.push(&[x, -x]).unwrap();
        let peak = meter.finish().unwrap().overall();
        if x < floor {
            assert_eq!(peak, Reading::NoSignal)
        } else {
            let level = peak.value().unwrap();
            assert_eq!(level.lane, 0);
            assert_eq!(level.magnitude.get(), f64::from(x));
        }
    }
    meter.reset();
    assert_eq!(meter.push(&[1., f32::INFINITY]), Err(Error::Nonfinite));
    assert_eq!(meter.diagnostics().fault.unwrap().lane, Some(1));
    assert_eq!(meter.latest(), Err(Error::Invalid));
    assert_eq!(meter.finish(), Err(Error::Invalid));
}
