use transit_audio_peak::*;

#[test]
fn reports_every_exclusion_without_changing_peak() {
    let mut data = vec![-0., f32::from_bits(1), -1.25];
    for sign in [0, 1 << 31] {
        for e in 0..256 {
            for m in [0, 1, 0x400000, 0x7fffff] {
                data.push(f32::from_bits(sign | (e << 23) | m));
            }
        }
    }
    for block in data.chunks(17).chain([&[][..], &data[..], &[f32::INFINITY, f32::NEG_INFINITY, f32::NAN]]) {
        let report = sample_peak_report(block);
        assert_eq!(report.peak.to_bits(), sample_peak(block).to_bits());
        assert_eq!(report.nonfinite, block.iter().filter(|x| !x.is_finite()).count());
    }
    assert_eq!(sample_peak(&[f32::INFINITY, f32::NAN]).to_bits(), 0);
}
