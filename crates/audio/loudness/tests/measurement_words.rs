use transit_audio_loudness::measurement::*;

// Reproducibility pins are separate from accuracy controls. Exact binary
// inputs, both sections, weighted sum, two reduction grids and H16.
#[test]
fn ordered_words() {
    for rate in [44100, 48000] {
        let mut ps = PlanSlot::empty();
        let layout = Layout::new(2, &[Lane::standard(Role::C).ok(), Lane::standard(Role::Ls).ok()]).unwrap();
        let p = Plan::prepare(rate, &layout, &mut ps).unwrap();
        let mut k = PeakPlanSlot::empty();
        let q = PeakPlan::prepare(rate, 2, PeakMethod::H16, &mut k).unwrap();
        let mut h = PeakSlot::empty();
        let mut peak = Peak::new(q, &mut h).unwrap();
        let mut s = ProgrammeSlot::empty();
        let mut i = [0.; 37];
        let mut r = [0.; 11];
        let mut meter = Programme::new(p, 4 * u64::from(rate), Policy::CompleteWindows, &mut s, &mut i, &mut r).unwrap();
        for j in 0..4 * rate {
            let x = [((j * 7919 % 997) as f32 - 498.) / 1024., ((j * 13 % 223) as f32 - 111.) / if j < rate { 32. } else { 256. }];
            meter.push(&x).unwrap();
            peak.push(&x).unwrap();
        }
        let z = meter.finish().unwrap();
        let h = peak.finish().unwrap().overall().value().unwrap();
        let a = z.integrated().reading.value().unwrap();
        let b = z.range().reading.value().unwrap();
        let m = z.momentary().value().unwrap();
        let t = z.short_term().value().unwrap();
        let words = [
            a.power.get(),
            a.lufs.get(),
            b.low.get(),
            b.high.get(),
            b.span.get(),
            m.level.lufs.get(),
            t.level.lufs.get(),
            z.maximum_momentary().value().unwrap().level.power.get(),
            z.maximum_short_term().value().unwrap().level.power.get(),
            h.magnitude.get(),
            h.estimate_dbfs.get(),
        ]
        .map(f64::to_bits);
        let pin = if rate == 44100 {
            [
                0x400bd1e74e544d76,
                0x4012e2fb314dacfa,
                0x3feb18e86bea556e,
                0x4013763b871522b5,
                0x401e5fb95b4dd906,
                0xc012ac138987d24f,
                0xc012abdcfa0a99b6,
                0x402b9b063b651c94,
                0x4013763b871522b5,
                0x401122a7e462e89a,
                0x402945f9e2a166de,
            ]
        } else {
            [
                0x400c459be54acbd5,
                0x40132aa6b9a3f50c,
                0x3feb8a62afe87e57,
                0x4013c6ac19178692,
                0x401e5eca81066040,
                0xc012646c78ee0004,
                0xc012638b7f2f10aa,
                0x402c0b9fefac118c,
                0x4013c6ac19178692,
                0x401122a7e462e89a,
                0x402945f9e2a166de,
            ]
        };
        assert_eq!(words, pin);
        assert_eq!(b.ranks, [1, 10]);
    }
}
#[test]
fn widths_and_exclusions() {
    for width in 1..=16 {
        let lanes: Vec<_> =
            (1..=width).map(|id| Lane::speaker(id, Geometry::ConfirmedRenderedSpeaker, if id == 1 { 16. } else { 0. }).ok()).collect();
        let mut s = PlanSlot::empty();
        let p = Plan::prepare(48000, &Layout::new(width as u8, &lanes).unwrap(), &mut s).unwrap();
        let mut bank = ProgrammeSlot::empty();
        let mut m = Programme::new(p, 1, Policy::CompleteWindows, &mut bank, &mut [], &mut []).unwrap();
        let mut x = vec![f32::MAX; width as usize];
        m.push(&x).unwrap();
        x[width as usize - 1] = f32::NAN;
        assert_eq!(m.push(&x), Err(Error::Nonfinite));
        assert_eq!(m.diagnostics().fault.unwrap().lane, Some(width as usize - 1));
    }
}
