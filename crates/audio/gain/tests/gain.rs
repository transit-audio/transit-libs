mod common;

use common::{Fnv, dd, hex_words, ulp32};
use transit_audio_gain::{MAX_DB, MIN_DB, consts::DB_TO_LOG2, db_to_gain, gain_to_db, pan_gains};
use transit_math_portable::f32 as single;

fn reference(text: &str, checksum: u64) -> Vec<Vec<u32>> {
    let blocks = hex_words(text);
    let mut hash = Fnv::new();
    for word in blocks.iter().flatten() {
        hash.bytes(&word.to_le_bytes());
    }
    assert_eq!(hash.0, checksum);
    blocks
}

#[test]
fn hundredths_including_every_tenth() {
    let table = reference(include_str!("data/gain_grid.txt"), 0x4a46_0ec6_37a0_e18c);
    assert_eq!(table.len(), 1);
    assert_eq!(table[0].len(), 19_201);
    let mut previous = -1.0;
    for (k, &bits) in (-14_400..=4_800).zip(&table[0]) {
        let db = k as f32 / 100.0;
        if k % 10 == 0 {
            assert_eq!(db.to_bits(), ((k / 10) as f32 / 10.0).to_bits());
        }
        assert_eq!(dd::round_f32(dd::db_to_gain(db)).to_bits(), bits, "oracle at {db}");
        let gain = db_to_gain(db);
        assert_eq!(gain.to_bits(), if k == -14_400 { 0 } else { bits }, "gain at {db}");
        assert!(gain > previous);
        previous = gain;
        let error = (f64::from(gain_to_db(gain)) - f64::from(db)).abs();
        assert!(error <= 1e-6 + ulp32(f64::from(db)), "error {error} at {db}");
    }
}

#[test]
fn decades_and_single_precision_control() {
    let mut misses = Vec::new();
    for level in (-140..=200).step_by(20) {
        let db = level as f32;
        let expected = dd::round_f32(dd::db_to_gain(db));
        assert_eq!(db_to_gain(db), expected, "{level}");
        if level <= 40 && single::exp2(db * DB_TO_LOG2) != expected {
            misses.push(level);
        }
    }
    assert_eq!(misses, [-140, -120, -100, -80, -60, -40, 20, 40]);
    assert_eq!(single::exp2(20.0 * DB_TO_LOG2), 9.999_999);
    // Independently round negative powers of ten by parsing the exact decimal.
    for n in 1..=7 {
        let level = -20.0 * n as f32;
        let exact = format!("1e-{n}").parse::<f32>().unwrap();
        assert_eq!(db_to_gain(level).to_bits(), exact.to_bits());
        assert!((gain_to_db(exact) - level).abs() <= level.next_up() - level);
    }
    let mut power = 1_u64;
    for level in (0..=200).step_by(20) {
        let gain = power as f32;
        assert_eq!(db_to_gain(level as f32), gain);
        assert_eq!(gain_to_db(gain), level as f32);
        assert_eq!(gain_to_db(-gain), level as f32);
        power *= 10;
    }
}

#[test]
fn consecutive_inputs_around_each_decade() {
    for level in (-140..=200).step_by(20) {
        let mut low = level as f32;
        let mut high = low;
        for _ in 0..32_768 {
            let lower = low.next_down();
            let higher = high.next_up();
            assert!(db_to_gain(lower) <= db_to_gain(low), "{low}");
            assert!(db_to_gain(high) <= db_to_gain(higher), "{high}");
            (low, high) = (lower, higher);
        }
    }
}

#[test]
fn limits_and_exceptional_amplitudes() {
    assert_eq!((MIN_DB, MAX_DB), (-144.0, 200.0));
    for db in [MIN_DB, MIN_DB.next_down(), f32::NEG_INFINITY, f32::NAN] {
        assert_eq!(db_to_gain(db).to_bits(), 0);
    }
    assert_eq!(db_to_gain(-0.0).to_bits(), 1.0_f32.to_bits());
    assert_eq!(db_to_gain(-f32::NAN).to_bits(), 0);
    assert!(db_to_gain(MIN_DB.next_up()) > 0.0);
    assert!(db_to_gain(MAX_DB.next_down()) < 1e10);
    for db in [MAX_DB, MAX_DB.next_up(), f32::INFINITY] {
        assert_eq!(db_to_gain(db), 1e10);
    }
    for gain in [0.0, -0.0, f32::NAN, f32::from_bits(1), f32::MIN_POSITIVE, -1e-9] {
        assert_eq!(gain_to_db(gain), MIN_DB);
    }
    for gain in [f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(gain_to_db(gain), f32::MAX);
    }
    assert!(gain_to_db(f32::MAX) > MAX_DB);
}

#[test]
fn pan_reference_channels() {
    let blocks = reference(include_str!("data/pan_grid.txt"), 0x1648_bbb3_a5ab_5229);
    assert_eq!(blocks.len(), 3);
    for (law, words) in [-3.0, -4.5, -6.0].into_iter().zip(blocks) {
        assert_eq!(words.len(), 398);
        for (k, &pair) in (-99..=99).zip(words.as_chunks::<2>().0) {
            let (l, r) = pan_gains(k as f32 / 100.0, law);
            assert_eq!([l.to_bits(), r.to_bits()], pair, "{law} at {k}/100");
        }
    }
}

#[test]
fn pan_sweep_and_extremes() {
    for law in [0.0, -3.0, -4.5, -6.0] {
        for p in [1.0, 1.0_f32.next_up(), 2.0, 1e30, f32::INFINITY] {
            assert_eq!(pan_gains(p, law), (0.0, 1.0));
            assert_eq!(pan_gains(-p, law), (1.0, 0.0));
        }
        assert_eq!(pan_gains(f32::NAN, law), pan_gains(0.0, law));
        assert_eq!(pan_gains(-0.0, law), pan_gains(0.0, law));
        let mut previous = (1.0, 0.0);
        for k in -1000..=1000 {
            let p = k as f32 / 1000.0;
            let (l, r) = pan_gains(p, law);
            assert_eq!((r, l), pan_gains(-p, law));
            assert!(l <= previous.0 && r >= previous.1);
            if law == 0.0 {
                let (near, far) = if p < 0.0 { (l, r) } else { (r, l) };
                assert_eq!(near, 1.0);
                assert_eq!(far, 1.0 - p.abs());
                assert_eq!(r.total_cmp(&l), k.cmp(&0));
            }
            previous = (l, r);
        }
    }
}
