use transit_audio_loudness::measurement::*;

fn mono() -> Layout {
    Layout::new(1, &[Lane::standard(Role::C).ok()]).unwrap()
}
#[test]
fn admission() {
    let c = Lane::standard(Role::C).ok();
    let custom = Lane::speaker(1, Geometry::ConfirmedRenderedSpeaker, 1.).ok();
    assert_eq!(Layout::new(0, &[]), Err(Error::Width));
    assert_eq!(Layout::new(17, &[]), Err(Error::Width));
    assert_eq!(Layout::new(1, &[]), Err(Error::Length));
    assert_eq!(Layout::new(3, &[c, c, None]), Err(Error::MissingLane(2)));
    assert_eq!(Layout::new(2, &[c, c]), Err(Error::DuplicateRole(1)));
    assert_eq!(Layout::new(2, &[custom, custom]), Err(Error::DuplicateSpeaker(1)));
    assert_eq!(Layout::new(1, &[Lane::standard(Role::Lfe).ok()]), Err(Error::Weight));
    assert_eq!(Lane::standard(Role::Speaker(1)), Err(Error::Role));
    assert_eq!(Lane::speaker(0, Geometry::ConfirmedRenderedSpeaker, f64::NAN), Err(Error::Role));
    assert_eq!(Lane::speaker(1, Geometry::Unconfirmed, 1.), Err(Error::Role));
    for w in [-0., 0., 0.0625, 16., 1.] {
        let l = Lane::speaker(1, Geometry::ConfirmedRenderedSpeaker, w).unwrap();
        assert_eq!(l.weight().to_bits(), w.abs().to_bits());
    }
    for w in [-1., f64::NAN, f64::INFINITY, 0.0625f64.next_down(), 16f64.next_up(), f64::from_bits(1)] {
        assert_eq!(Lane::speaker(1, Geometry::ConfirmedRenderedSpeaker, w), Err(Error::Weight));
    }
    for (rate, reason) in [
        (0, Error::Rate),
        (44099, Error::Rate),
        (44101, Error::NotQualified),
        (88200, Error::NotQualified),
        (96000, Error::NotQualified),
        (176400, Error::NotQualified),
        (192000, Error::NotQualified),
        (192001, Error::Rate),
    ] {
        assert_eq!(Plan::requirements(rate, &mono()), Err(reason));
        assert_eq!(Plan::prepare(rate, &mono(), &mut PlanSlot::empty()).err(), Some(reason));
    }
}
#[test]
fn controls() {
    for (a, word, mask) in [(Architecture::X64, 0x1f80, 0x7f80u64), (Architecture::Aarch64, 0, 0xc09f00)] {
        for j in 0..64 {
            let Controls::Known { nearest, masked, .. } = classify_controls(a, word ^ (1 << j)) else { panic!() };
            assert_eq!(nearest && masked, mask & (1 << j) == 0);
        }
    }
    for (a, w) in [(Architecture::X64, 0x9fc0), (Architecture::Aarch64, 0x01000001)] {
        assert_eq!(classify_controls(a, w), Controls::Known { nearest: true, masked: true, flush_output: true, input_flag: true, alternate: false });
    }
    assert_eq!(classify_controls(Architecture::Unknown, 0), Controls::UnknownArchitecture);
}
#[test]
fn lifecycle() {
    let mut p = PlanSlot::empty();
    let layout = Layout::new(2, &[Lane::standard(Role::L).ok(), Lane::standard(Role::Lfe).ok()]).unwrap();
    let plan = Plan::prepare(48000, &layout, &mut p).unwrap();
    let mut s = ProgrammeSlot::empty();
    let policy = Policy::CompleteWindows;
    let req = Programme::requirements(plan, 48000 * 86400u64, policy).unwrap();
    assert_eq!((req.integrated.count, req.range.count), (863997, 863971));
    assert!(req.slot.element_bytes <= 81920);
    let mut buf = [-1.; 2];
    assert_eq!(Programme::new(plan, 24000, policy, &mut s, &mut buf[..1], &mut []).err(), Some(Error::Capacity));
    assert_eq!(buf, [-1.; 2]);
    {
        let mut m = Programme::new(plan, 19200, policy, &mut s, &mut buf, &mut []).unwrap();
        assert_eq!(m.finish(), Err(Error::Empty));
        assert_eq!(m.report(), Err(Error::Pending));
        assert_eq!(m.push(&[0., f32::NAN]), Err(Error::Nonfinite));
        let d = m.diagnostics();
        assert_eq!(d.fault.unwrap().lane, Some(1));
        assert_eq!(m.push(&[]), Err(Error::Invalid));
        assert_eq!(m.diagnostics(), d);
        m.reset();
        assert_eq!(m.push(&[]), Err(Error::Width));
        m.reset();
        for j in 1..=19200 {
            let p = m.push(&[0., 1.]).unwrap();
            assert_eq!(p.tick_closed, j % 480 == 0);
            assert_eq!(p.hop_closed, j % 4800 == 0);
        }
        assert_eq!(m.finish_with_1500ms_zero_input(), Err(Error::Policy));
        let report = m.finish().unwrap();
        assert_eq!(report.integrated().reading, Reading::NoSignal);
        assert_eq!(report.range().reading, Reading::Incomplete);
        assert_eq!(m.report(), Ok(report));
        assert_eq!(m.finish(), Err(Error::Finished));
        assert_eq!(m.push(&[]), Err(Error::Finished));
        m.reset();
        assert_eq!(m.report(), Err(Error::Pending));
        assert_eq!(m.diagnostics(), Diagnostics::default());
    }
    assert_eq!(buf, [0., -1.]);
    let mut m = Programme::new(plan, 0, policy, &mut s, &mut [], &mut []).unwrap();
    assert_eq!(m.push(&[0., 0.]), Err(Error::Capacity));
    assert_eq!(m.finish(), Err(Error::Invalid));
}
#[test]
fn tail_is_range_only() {
    let mut p = PlanSlot::empty();
    let plan = Plan::prepare(44100, &mono(), &mut p).unwrap();
    let run = |policy| {
        let mut s = ProgrammeSlot::empty();
        let n = 44100 * 3 + 137;
        let mut i = [0.; 27];
        let mut r = [0.; 16];
        let mut m = Programme::new(plan, n, policy, &mut s, &mut i, &mut r).unwrap();
        for j in 0..n {
            m.push(&[if j % 2 == 0 { 0.5 } else { -0.5 }]).unwrap();
        }
        match policy {
            Policy::CompleteWindows => m.finish(),
            _ => m.finish_with_1500ms_zero_input(),
        }
        .unwrap()
    };
    let a = run(Policy::CompleteWindows);
    let b = run(Policy::ZeroInput1500ms);
    assert_eq!(a.range().candidates, 1);
    assert_eq!(a.range().reading.value().unwrap().span.get(), 0.);
    let range = b.range();
    assert_eq!((range.candidates, range.absolute, range.kept), (16, 16, 16));
    assert_eq!(range.reading.value().unwrap().ranks, [2, 14]);
    assert!(b.range().reading.value().unwrap().span.get() > 2.);
    assert_eq!(a.integrated(), b.integrated());
    assert_eq!(a.momentary(), b.momentary());
    assert_eq!(a.maximum_short_term(), b.maximum_short_term());
    assert_eq!(a.diagnostics(), b.diagnostics());
    assert_eq!(a.short_term().value().unwrap().end, 132300);
    assert_ne!(a.definition(), b.definition());
}
