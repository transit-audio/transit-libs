//! Fixtures reported by Will Ren (GitHub willren5), transit-audio/transit
//! issues #996 and #998. See docs/measurement.md for inputs and oracle.
use transit_audio_loudness::measurement::*;
use transit_math_portable::f64 as math;

fn tone(rate: usize, f: usize, milli: i32) -> Vec<f32> {
    let a = core::f64::consts::SQRT_2 * math::pow(10., f64::from(milli) / 20000.);
    (0..rate / 10).map(|j| (a * math::sin(core::f64::consts::TAU * f as f64 * j as f64 / rate as f64)) as f32).collect()
}
fn crc(values: impl Iterator<Item = f32>) -> u32 {
    let mut x = u32::MAX;
    for v in values {
        x ^= v.to_bits();
        for _ in 0..32 {
            x = (x >> 1) ^ ((x & 1).wrapping_neg() & 0xedb88320)
        }
    }
    !x
}
fn measure(rate: usize, roles: &[Role], active: usize, frames: usize, input: impl Iterator<Item = f32>) -> Statistic<Level> {
    let lanes: Vec<_> = roles
        .iter()
        .map(|&r| {
            Some(match r {
                Role::Speaker(i) => Lane::speaker(i, Geometry::ConfirmedRenderedSpeaker, if i == 10 { 1. } else { 1.41 }).unwrap(),
                _ => Lane::standard(r).unwrap(),
            })
        })
        .collect();
    let layout = Layout::new(roles.len() as u8, &lanes).unwrap();
    let mut slot = PlanSlot::empty();
    let plan = Plan::prepare(rate as u32, &layout, &mut slot).unwrap();
    let mut store = ProgrammeSlot::empty();
    let mut i = [0.; 197];
    let mut r = [0.; 171];
    let mut meter = Programme::new(plan, frames as u64, Policy::CompleteWindows, &mut store, &mut i, &mut r).unwrap();
    let mut x = vec![0.; roles.len()];
    for v in input {
        x[active] = v;
        meter.push(&x).unwrap();
    }
    let report = meter.finish().unwrap();
    assert_eq!(report.diagnostics().source, frames as u64);
    report.integrated()
}
#[test]
fn explicit_roles() {
    use Role::*;
    let x = tone(48000, 1000, -20000);
    assert_eq!(crc(x.iter().copied()), 0x9f1ce131);
    const FULL: f64 = -19.993445367711126;
    const SUR: f64 = -18.501254241157327;
    for (lanes, j, expected) in [
        (&[L, R, C, Lfe, Ls, Rs][..], 3, None),
        (&[L, R, C, Speaker(10), Ls, Rs], 3, Some(FULL)),
        (&[L, R, C, Ls, Rs, Speaker(1)], 3, Some(SUR)),
        (&[L, R, C, Lfe, Ls, Rs], 4, Some(SUR)),
        (&[L, R, C, Lfe, Ls, Rs, Speaker(2), Speaker(3)], 3, None),
        (&[L, R, C, Lfe, Ls, Rs, Speaker(2), Speaker(3)], 4, Some(SUR)),
        (&[L, R, C, Speaker(10), Ls, Rs, Speaker(2), Speaker(3)], 3, Some(FULL)),
        (&[L, R, C, Lfe, Speaker(10), Rs, Speaker(2), Speaker(3)], 4, Some(FULL)),
    ] {
        let v = measure(48000, lanes, j, 24000, x.iter().copied().cycle().take(24000));
        assert_eq!((v.candidates, v.absolute, v.kept), (2, if expected.is_some() { 2 } else { 0 }, if expected.is_some() { 2 } else { 0 }));
        if let Some(y) = expected {
            assert!((v.reading.value().unwrap().lufs.get() - y).abs() < 1e-5)
        } else {
            assert_eq!(v.reading, Reading::NoSignal)
        }
    }
}

// Test-only Gaussian-windowed sinc prefilter for conversion to 48 kHz.
// No public high-rate admission. Every chunk is an integral phase cycle.
fn filters(rate: usize) -> Vec<Vec<f64>> {
    let m = match rate {
        88200 => 80,
        176400 => 40,
        _ => 1,
    };
    let r = rate.div_ceil(500) as i32;
    (0..m)
        .map(|j| {
            let mut row: Vec<_> = (-r..=r)
                .map(|k| {
                    let t = (f64::from(k) - f64::from(j) / f64::from(m)) / rate as f64;
                    let a = core::f64::consts::PI * 44000. * t;
                    let sinc = if a == 0. { 1. } else { math::sin(a) / a };
                    let w = t / 0.000325;
                    sinc * math::exp(-0.5 * w * w)
                })
                .collect();
            let s: f64 = row.iter().sum();
            for v in &mut row {
                *v /= s
            }
            row
        })
        .collect()
}
fn grid(full: bool) {
    let mut low = [f64::INFINITY; 649];
    let mut high = [f64::NEG_INFINITY; 649];
    let mut tested = 0;
    let mut table = Vec::new();
    for (index, line) in include_str!("willren5.csv").lines().skip(1).enumerate() {
        let cols: Vec<_> = line.split(',').collect();
        let rate: usize = cols[0].parse().unwrap();
        let i: usize = cols[1].parse().unwrap();
        assert_eq!(i, index % 649);
        assert_eq!(rate, [44100, 48000, 88200, 96000, 176400, 192000][index / 649]);
        if !full && (!matches!(i, 0 | 9 | 10) || rate > 48000) {
            continue;
        }
        let j = i.saturating_sub(1);
        let f = [1000, 100, 440, 1500][j / 162];
        let loud = if i == 0 { 33000 } else { -20200 + 50 * ((j / 18) % 9) as i32 };
        let quiet = if i == 0 { loud } else { loud - 12700 - 25 * ((j / 2) % 9) as i32 };
        let mut a = tone(rate, f, quiet);
        let mut b = tone(rate, f, loud);
        if j % 2 == 1 {
            core::mem::swap(&mut a, &mut b)
        }
        assert_eq!(crc(a.iter().chain(&b).copied()), u32::from_str_radix(cols[2], 16).unwrap(), "rate {rate} case {i}");
        let target = rate.min(48000);
        let h = target / 10;
        let chunks = if rate == target {
            [a.as_slice(), &a, &a, &b, &b, &b].concat()
        } else {
            if i == 0 {
                table = filters(rate)
            }
            let radius = table[0].len() / 2;
            let mut x = vec![0.; radius];
            for y in [&a, &b] {
                for _ in 0..3 {
                    x.extend_from_slice(y)
                }
            }
            x.resize(x.len() + radius, 0.);
            (0..6 * h)
                .map(|o| {
                    let center = o * rate / 48000;
                    let p = (o * rate % 48000) * table.len() / 48000;
                    table[p].iter().zip(&x[center..]).fold(0., |sum, (&w, &v)| sum + w * f64::from(v)) as f32
                })
                .collect()
        };
        let samples = (0..200).flat_map(|n| {
            let m = match n {
                0 => 0,
                1..=98 => 1,
                99 => 2,
                100 => 3,
                101..=198 => 4,
                _ => 5,
            };
            chunks[m * h..(m + 1) * h].iter().copied()
        });
        let result = measure(target, &[Role::C], 0, 200 * h, samples);
        assert_eq!((result.candidates, result.absolute, result.kept), (197, 197, cols[4].parse().unwrap()));
        let expected: f64 = cols[3].parse().unwrap();
        let actual = result.reading.value().unwrap().lufs.get();
        assert!((actual - expected).abs() <= 1e-5, "rate {rate} case {i} {actual} vs {expected}");
        low[i] = low[i].min(actual);
        high[i] = high[i].max(actual);
        assert!(high[i] - low[i] < 0.1);
        tested += 1;
    }
    assert_eq!(tested, if full { 649 * 6 } else { 6 });
}
#[test]
fn flip_both_orders_and_over_range() {
    grid(false)
}
#[test]
#[ignore = "full 3894-programme qualification, run explicitly in release"]
fn complete_grid() {
    grid(true)
}
