use transit_audio_loudness::{CapacityExceeded, ExactIntegrated, Integrated, required_blocks};

#[test]
fn storage_covers_complete_windows_only_and_refusal_is_terminal() {
    assert_eq!(required_blocks(0, 0), None);
    assert_eq!(required_blocks(u32::MAX, u64::MAX), None);
    assert_eq!(required_blocks(1_000, u64::MAX), Some(u64::MAX / 100 - 3));
    assert_eq!(required_blocks(48_000, 48_000 * 86_400), Some(863_997));
    assert_eq!(required_blocks(1_005, 403), Some(0));
    assert_eq!(required_blocks(1_005, 404), Some(1));
    assert_eq!(required_blocks(1_005, 505), Some(2));
    assert!(ExactIntegrated::new(48_000, [f32::INFINITY], &mut []).is_none());
    assert!(ExactIntegrated::new(48_000, [0.; 65], &mut []).is_none());
    assert!(ExactIntegrated::new(48_000, [], &mut []).is_none());
    let mut storage = [f64::NAN; 2];
    let mut m = ExactIntegrated::new(1_005, [1.], &mut storage[..1]).unwrap();
    for _ in 0..504 {
        m.push(&[1.]).unwrap();
    }
    assert_eq!(m.push(&[1.]), Err(CapacityExceeded));
    assert_eq!(m.push(&[0.]), Err(CapacityExceeded));
    assert_eq!(m.finish(), Err(CapacityExceeded));
    assert_eq!(storage[0], 1.);
    assert!(storage[1].is_nan());

    for frames in [0, 399, 400, 499, 500] {
        let len = required_blocks(1_000, frames).unwrap() as usize;
        let mut m = ExactIntegrated::new(1_000, [1.], &mut storage[..len]).unwrap();
        for _ in 0..frames {
            m.push(&[0.]).unwrap();
        }
        assert_eq!(m.finish(), Ok(None));
    }
    let mut empty = ExactIntegrated::new(1_000, [0.], &mut []).unwrap();
    for _ in 0..399 {
        empty.push(&[0.]).unwrap();
    }
    assert_eq!(empty.push(&[0.]), Err(CapacityExceeded));
}

#[test]
fn excluded_lanes_and_large_energies() {
    let mut slots = [f64::NAN; 2];
    let mut m = ExactIntegrated::new(1_000, [1., 1., 1., 0., 1.41, 1.41], &mut slots).unwrap();
    for _ in 0..400 {
        m.push(&[0., f32::NAN, f32::INFINITY, f32::MAX, 1., 0.]).unwrap();
    }
    assert!((m.finish().unwrap().unwrap() - 0.801_191).abs() < 0.000_01);
    assert_eq!(slots[0], f64::from(1.41_f32));
    assert!(slots[1].is_nan());
    let mut m = ExactIntegrated::new(1_000, [f32::MAX; 64], &mut slots).unwrap();
    for _ in 0..500 {
        m.push(&[f32::MAX; 64]).unwrap();
    }
    // -0.691 + 10 log10(64 × f32::MAX³), evaluated at 100 decimal digits.
    assert_eq!(m.finish().unwrap().map(f32::to_bits), Some(0x4492_aa6e));
}

// Test-only 48 kHz weighting from ITU-R BS.1770-6, Annex 1, Tables 1–2.
// Use binary64 delay state and narrow only the final filtered sample.
#[derive(Default)]
struct Filter([[f64; 2]; 2]);
impl Filter {
    fn sample(&mut self, x: f32) -> f32 {
        let mut v = f64::from(x);
        for (state, [b0, b1, b2, a1, a2]) in self.0.iter_mut().zip([
            [1.53512485958697, -2.69169618940638, 1.19839281085285, -1.69065929318241, 0.73248077421585],
            [1., -2., 1., -1.99004745483398, 0.99007225036621],
        ]) {
            let y = b0 * v + state[0];
            *state = [b1 * v - a1 * y + state[1], b2 * v - a2 * y];
            v = y;
        }
        v as f32
    }
}

fn tone(peak: f64) -> [f32; 48] {
    core::array::from_fn(|i| (peak * (core::f64::consts::TAU * i as f64 / 48.).sin()) as f32)
}

#[test]
fn a_bright_step_among_quiet_blocks_changes_the_reading_by_22_56_lu() {
    // Independent rational reference: 5 survivors of 1,000. The live
    // center admits the quiet cluster, producing a much lower reading.
    let quiet = tone(0.0019264157 * core::f64::consts::SQRT_2);
    let bright = tone(0.183234 * core::f64::consts::SQRT_2);
    let mut filter = Filter::default();
    let mut slots = [0.; 1_000];
    let mut exact = ExactIntegrated::new(48_000, [1.], &mut slots).unwrap();
    let mut live = Integrated::new(48_000, [1.]).unwrap();
    for step in 0..1_003 {
        let wave = if step == 500 { &bright } else { &quiet };
        for _ in 0..100 {
            for &x in wave {
                let frame = [filter.sample(x)];
                live.push(&frame);
                exact.push(&frame).unwrap();
            }
        }
    }
    assert_eq!(live.gated_blocks(), 1_000);
    let reading = exact.finish().unwrap().unwrap();
    assert!((reading + 21.721_214).abs() < 0.000_01, "{reading}");
    assert!((live.integrated_lufs().unwrap() + 44.278_53).abs() < 0.000_01);
    let total: f64 = slots.iter().sum();
    assert_eq!(slots.iter().filter(|&&e| e * 10_000. > total).count(), 5);
}

#[test]
fn integrated_portions_of_ebu_tech_3341_signals_one_through_three() {
    // Synthetic reconstructions of Table 1. Stereo, in phase, 1 kHz.
    for (segments, target) in [(&[(20, -23.)][..], -23.), (&[(20, -33.)][..], -33.), (&[(10, -36.), (60, -23.), (10, -36.)][..], -23.)] {
        let mut slots = [0.; 797];
        let mut m = ExactIntegrated::new(48_000, [1., 1.], &mut slots).unwrap();
        let mut filter = Filter::default();
        for &(seconds, db) in segments {
            let wave = tone(10_f64.powf(db / 20.));
            for _ in 0..seconds * 1_000 {
                for x in wave {
                    m.push(&[filter.sample(x); 2]).unwrap();
                }
            }
        }
        let actual = m.finish().unwrap().unwrap();
        assert!((actual - target).abs() < 0.1, "{actual}");
    }
}

#[test]
fn integer_reference_for_overlapping_blocks() {
    // One signed Q15 value per step. Each energy is the sum of four
    // integer squares divided by 2^32. Absolute floor in these units
    // is 503.57001388756... . Membership needs no floating-point math.
    let mut seed = 0x5eeda11_u32;
    // Round -0.691 + 10 log10(sum / (count × 2^32)) at 100 decimal
    // digits to the nearest f32, independently of the host logarithm.
    for (range, count, total, expected) in [
        (11, 0, 0, None),
        (16, 0, 0, None),
        (64, 1_000, 5_339_312, Some(0xc26e_fba5)),
        (512, 1_000, 347_433_552, Some(0xc226_7291)),
        (32_768, 999, 1_450_453_490_594, Some(0xc0ac_d6c2)),
    ] {
        let mut slots = [0.; 1_000];
        let mut meter = ExactIntegrated::new(1_000, [1.], &mut slots).unwrap();
        let mut squares = Vec::new();
        for _ in 0..1_003 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let v = seed % range;
            squares.push(u64::from(v * v));
            for _ in 0..100 {
                meter.push(&[v as f32 / 32_768.]).unwrap();
            }
        }
        let mut blocks: Vec<u64> = squares.windows(4).map(|x| x.iter().sum()).filter(|&e| e > 503).collect();
        let n = blocks.len() as u64;
        let sum: u64 = blocks.iter().sum();
        blocks.retain(|&e| 10 * n * e > sum);
        assert_eq!((blocks.len(), blocks.iter().sum::<u64>()), (count, total));
        assert_eq!(meter.finish().unwrap().map(f32::to_bits), expected);
    }
}
