#[path = "oracle/exact_accuracy.rs"]
mod exact_accuracy;
#[path = "oracle/fixtures.rs"]
mod fixtures;
#[path = "oracle/provisional_adapter.rs"]
mod provisional_adapter;
#[path = "oracle/reference_model.rs"]
mod reference_model;

use fixtures::{
    ACCURACY_MAGNITUDES, CAPACITIES, DIRECTED_INTERIORS, INTERIOR_FRACTIONS, INVALID_FRACTIONS, LITERAL_RESULTS, SAMPLE_BITS, Sequence,
    ZERO_FRACTIONS, invalid_ages, poisoned_storage,
};
use provisional_adapter::{Error, Subject};
use reference_model::{Reference, ordered_interior};

fn bits_equal(actual: f32, expected: f32, age: usize) {
    assert_eq!(actual.to_bits(), expected.to_bits(), "age={age} actual={:08x} expected={:08x}", actual.to_bits(), expected.to_bits(),);
}

fn interior_equal(actual: f32, expected: f32, a: f32, b: f32, fraction: f32) {
    let equivalent = if expected.is_nan() { actual.is_nan() } else { actual.to_bits() == expected.to_bits() };

    assert!(
        equivalent,
        "a={:08x} b={:08x} f={:08x} actual={:08x} expected={:08x}",
        a.to_bits(),
        b.to_bits(),
        fraction.to_bits(),
        actual.to_bits(),
        expected.to_bits(),
    );
}

fn check_history(subject: &Subject<'_>, reference: &Reference) {
    let capacity = reference.capacity();

    assert_eq!(subject.capacity(), capacity);

    for age in 1..=capacity {
        let expected = reference.integer(age).unwrap();
        bits_equal(subject.integer(age).unwrap(), expected, age);

        for &fraction_bits in ZERO_FRACTIONS {
            let fraction = f32::from_bits(fraction_bits);
            bits_equal(subject.linear(age, fraction).unwrap(), expected, age);
        }
    }

    let beyond = capacity.checked_add(1).unwrap();

    assert_eq!(subject.integer(beyond), Err(Error::InvalidAge));

    for &fraction_bits in ZERO_FRACTIONS {
        assert_eq!(subject.linear(beyond, f32::from_bits(fraction_bits)), Err(Error::InvalidAge),);
    }

    assert_eq!(subject.capacity(), capacity);
}

fn check_silence(subject: &Subject<'_>, capacity: usize) {
    assert_eq!(subject.capacity(), capacity);

    for age in 1..=capacity {
        assert_eq!(subject.integer(age).unwrap().to_bits(), 0);

        for &fraction_bits in ZERO_FRACTIONS {
            let fraction = f32::from_bits(fraction_bits);
            assert_eq!(subject.linear(age, fraction).unwrap().to_bits(), 0);
        }

        if age < capacity {
            for &fraction_bits in INTERIOR_FRACTIONS {
                let fraction = f32::from_bits(fraction_bits);
                assert_eq!(subject.linear(age, fraction).unwrap().to_bits(), 0);
            }
        }
    }

    let beyond = capacity.checked_add(1).unwrap();

    assert_eq!(subject.integer(beyond), Err(Error::InvalidAge));
    assert_eq!(subject.linear(beyond, 0.0), Err(Error::InvalidAge));
    assert_eq!(subject.linear(beyond, -0.0), Err(Error::InvalidAge));

    for &fraction_bits in INTERIOR_FRACTIONS {
        assert_eq!(subject.linear(capacity, f32::from_bits(fraction_bits)), Err(Error::InvalidAge), "capacity={capacity} f={fraction_bits:08x}",);
    }

    assert_eq!(subject.capacity(), capacity);
}

fn check_interior(subject: &Subject<'_>, reference: &Reference, age: usize, fraction: f32) {
    let a = reference.integer(age).unwrap();
    let b = reference.integer(age + 1).unwrap();
    let expected = reference.linear(age, fraction).unwrap();
    let actual = subject.linear(age, fraction).unwrap();

    interior_equal(actual, expected, a, b, fraction);
}

fn check_rejections(subject: &Subject<'_>, reference: &Reference) {
    let capacity = reference.capacity();

    assert_eq!(subject.capacity(), capacity);

    for age in invalid_ages(capacity) {
        assert_eq!(subject.integer(age), Err(Error::InvalidAge), "integer age={age}",);

        for &fraction_bits in ZERO_FRACTIONS.iter().chain(INTERIOR_FRACTIONS).chain(INVALID_FRACTIONS) {
            let fraction = f32::from_bits(fraction_bits);

            assert_eq!(subject.linear(age, fraction), Err(Error::InvalidAge), "capacity={capacity} age={age} f={fraction_bits:08x}",);
        }

        check_history(subject, reference);
    }

    for age in 1..=capacity {
        for &fraction_bits in INVALID_FRACTIONS {
            let fraction = f32::from_bits(fraction_bits);

            assert_eq!(subject.linear(age, fraction), Err(Error::InvalidFraction), "capacity={capacity} age={age} f={fraction_bits:08x}",);
        }
    }

    for &fraction_bits in INTERIOR_FRACTIONS {
        let fraction = f32::from_bits(fraction_bits);

        assert_eq!(subject.linear(capacity, fraction), Err(Error::InvalidAge), "capacity={capacity} age={capacity} f={fraction_bits:08x}",);
    }

    for &fraction_bits in ZERO_FRACTIONS {
        let expected = reference.integer(capacity).unwrap();

        bits_equal(subject.linear(capacity, f32::from_bits(fraction_bits)).unwrap(), expected, capacity);
    }

    check_history(subject, reference);
}

fn load_pair(subject: &mut Subject<'_>, a: f32, b: f32) {
    subject.advance(b);
    subject.advance(a);
}

fn check_accuracy(subject: &Subject<'_>, a: f32, b: f32, fraction: f32) {
    let result = subject.linear(1, fraction).unwrap();

    assert!(
        exact_accuracy::within_bound(a, b, fraction, result),
        "accuracy a={:08x} b={:08x} f={:08x} result={:08x}",
        a.to_bits(),
        b.to_bits(),
        fraction.to_bits(),
        result.to_bits(),
    );
}

#[test]
fn empty_storage_is_explicitly_rejected() {
    let mut empty: [f32; 0] = [];

    assert!(matches!(Subject::new(&mut empty), Err(Error::EmptyStorage)));

    assert!(matches!(Reference::new(0), Err(())));
}

#[test]
fn poisoned_storage_starts_silent_at_every_age() {
    for &capacity in CAPACITIES {
        let mut storage = poisoned_storage(capacity);
        let subject = Subject::new(&mut storage).unwrap();

        check_silence(&subject, capacity);
        check_history(&subject, &Reference::new(capacity).unwrap());
    }
}

#[test]
fn singleton_retains_only_the_latest_bit_pattern() {
    let mut storage = poisoned_storage(1);
    let mut subject = Subject::new(&mut storage).unwrap();
    let mut reference = Reference::new(1).unwrap();

    assert_eq!(subject.capacity(), 1);
    check_silence(&subject, 1);
    check_rejections(&subject, &reference);

    for &bits in SAMPLE_BITS.iter().chain(SAMPLE_BITS.iter().rev()) {
        let value = f32::from_bits(bits);

        check_history(&subject, &reference);
        subject.advance(value);
        reference.advance(value);

        assert_eq!(subject.capacity(), 1);
        assert_eq!(subject.integer(1).unwrap().to_bits(), bits);
        check_history(&subject, &reference);

        for &fraction_bits in INTERIOR_FRACTIONS {
            assert_eq!(subject.linear(1, f32::from_bits(fraction_bits)), Err(Error::InvalidAge), "singleton f={fraction_bits:08x}",);
        }

        for &fraction_bits in INVALID_FRACTIONS {
            assert_eq!(subject.linear(1, f32::from_bits(fraction_bits)), Err(Error::InvalidFraction), "singleton f={fraction_bits:08x}",);
        }

        for &fraction_bits in ZERO_FRACTIONS {
            assert_eq!(subject.linear(1, f32::from_bits(fraction_bits)).unwrap().to_bits(), bits,);
        }
    }

    subject.reset();
    assert_eq!(subject.capacity(), 1);
    check_silence(&subject, 1);
}

#[test]
fn before_and_after_advance_follow_explicit_sample_time() {
    for &capacity in &[1_usize, 2, 3, 7, 8, 17, 32, 65, 127] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut stream = Vec::new();

        for time in 0..(5 * capacity + 7) {
            for age in 1..=capacity {
                let expected = if time >= age { stream[time - age] } else { 0_u32 };
                assert_eq!(subject.integer(age).unwrap().to_bits(), expected);
            }

            let bits = 0x3f00_0000 + time as u32;
            subject.advance(f32::from_bits(bits));
            stream.push(bits);

            for age in 1..=capacity {
                let expected = if stream.len() >= age { stream[stream.len() - age] } else { 0_u32 };
                assert_eq!(subject.integer(age).unwrap().to_bits(), expected);
            }
        }
    }
}

#[test]
fn oldest_slot_survives_until_the_next_advance() {
    for &capacity in CAPACITIES {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();

        for offset in 0..capacity {
            let bits = 0x4000_0000 + offset as u32;
            subject.advance(f32::from_bits(bits));
            assert_eq!(subject.integer(offset + 1).unwrap().to_bits(), 0x4000_0000);
        }

        for age in 1..=capacity {
            assert_eq!(subject.integer(age).unwrap().to_bits(), 0x4000_0000 + (capacity - age) as u32,);
        }

        subject.advance(f32::from_bits(0x8000_0001));

        for age in 1..=capacity {
            let expected = if age == 1 { 0x8000_0001 } else { 0x4000_0000 + (capacity + 1 - age) as u32 };

            assert_eq!(subject.integer(age).unwrap().to_bits(), expected);
        }
    }
}

#[test]
fn exact_taps_preserve_all_fixture_payloads_through_wrap() {
    for &capacity in &[2_usize, 3, 5, 8, 11, 16, 31, 33, 64, 67] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = Reference::new(capacity).unwrap();

        for round in 0..(capacity + SAMPLE_BITS.len() * 3) {
            let bits = SAMPLE_BITS[round % SAMPLE_BITS.len()];
            let value = f32::from_bits(bits);

            subject.advance(value);
            reference.advance(value);
            check_history(&subject, &reference);
        }
    }
}

#[test]
fn zero_fraction_preserves_bits_with_exceptional_neighbors() {
    let mut storage = poisoned_storage(3);
    let mut subject = Subject::new(&mut storage).unwrap();

    for &a_bits in SAMPLE_BITS {
        for &b_bits in SAMPLE_BITS {
            let a = f32::from_bits(a_bits);
            let b = f32::from_bits(b_bits);
            load_pair(&mut subject, a, b);

            for &fraction_bits in ZERO_FRACTIONS {
                let fraction = f32::from_bits(fraction_bits);

                assert_eq!(subject.linear(1, fraction).unwrap().to_bits(), a_bits);
                assert_eq!(subject.linear(2, fraction).unwrap().to_bits(), b_bits);
            }

            assert_eq!(subject.integer(1).unwrap().to_bits(), a_bits);
            assert_eq!(subject.integer(2).unwrap().to_bits(), b_bits);
        }
    }
}

#[test]
fn startup_interior_includes_logical_silence() {
    for &capacity in &[2_usize, 3, 5, 8, 13, 32, 37] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = Reference::new(capacity).unwrap();

        for written in 1..capacity {
            let bits = SAMPLE_BITS[(written * 11 + 7) % SAMPLE_BITS.len()];
            let value = f32::from_bits(bits);

            subject.advance(value);
            reference.advance(value);

            for &fraction_bits in INTERIOR_FRACTIONS {
                let fraction = f32::from_bits(fraction_bits);
                check_interior(&subject, &reference, written, fraction);
            }

            check_history(&subject, &reference);
        }
    }
}

#[test]
fn reset_at_each_phase_discards_all_prior_history() {
    for &capacity in &[1_usize, 2, 3, 5, 8, 13, 16, 31, 33, 65] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = Reference::new(capacity).unwrap();

        for phase in 0..=capacity {
            for index in 0..(2 * capacity + phase) {
                let value = f32::from_bits(SAMPLE_BITS[index % SAMPLE_BITS.len()]);
                subject.advance(value);
                reference.advance(value);
            }

            check_history(&subject, &reference);
            subject.reset();
            reference.reset();
            check_silence(&subject, capacity);

            subject.reset();
            reference.reset();
            check_history(&subject, &reference);

            for index in 0..(capacity + 2) {
                let value = f32::from_bits(0x8000_0001 + index as u32);
                subject.advance(value);
                reference.advance(value);
                check_history(&subject, &reference);
            }

            subject.reset();
            reference.reset();
        }
    }
}

#[test]
fn partial_overwrite_followed_by_reset_restarts_startup() {
    for &capacity in CAPACITIES {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();

        for count in [0, 1, capacity / 2, capacity.saturating_sub(1), capacity] {
            subject.reset();

            for index in 0..count {
                subject.advance(f32::from_bits(0xffc0_0001 + index as u32));
            }

            subject.reset();
            check_silence(&subject, capacity);

            subject.advance(f32::from_bits(0x8000_0000));
            assert_eq!(subject.integer(1).unwrap().to_bits(), 0x8000_0000);

            for age in 2..=capacity {
                assert_eq!(subject.integer(age).unwrap().to_bits(), 0);
            }
        }
    }
}

#[test]
fn invalid_controls_are_rejected_without_visible_state_changes() {
    for &capacity in &[1_usize, 2, 3, 7, 8, 17, 32, 65, 127] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = Reference::new(capacity).unwrap();

        check_rejections(&subject, &reference);

        for step in 0..(2 * capacity + 3) {
            let value = f32::from_bits(SAMPLE_BITS[step % SAMPLE_BITS.len()]);

            subject.advance(value);
            reference.advance(value);

            if step == 0 || step == capacity / 2 || step == capacity || step == 2 * capacity {
                check_rejections(&subject, &reference);
            }
        }

        check_history(&subject, &reference);

        for step in 0..(capacity + 3) {
            let value = f32::from_bits(0x3f00_1000 + step as u32);
            subject.advance(value);
            reference.advance(value);
            check_history(&subject, &reference);
        }

        subject.reset();
        reference.reset();
        check_rejections(&subject, &reference);
    }
}

#[test]
fn isolated_invalid_read_preserves_every_age_and_future_advances() {
    for &capacity in &[1_usize, 2, 5, 8, 17] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = Reference::new(capacity).unwrap();

        for index in 0..(capacity + 3) {
            let value = f32::from_bits(0x3f80_0000 + index as u32);
            subject.advance(value);
            reference.advance(value);
        }

        for age in invalid_ages(capacity) {
            assert_eq!(subject.integer(age), Err(Error::InvalidAge));
            check_history(&subject, &reference);

            for &fraction_bits in ZERO_FRACTIONS.iter().chain(INTERIOR_FRACTIONS).chain(INVALID_FRACTIONS) {
                assert_eq!(
                    subject.linear(age, f32::from_bits(fraction_bits)),
                    Err(Error::InvalidAge),
                    "capacity={capacity} age={age} f={fraction_bits:08x}",
                );

                check_history(&subject, &reference);
            }
        }

        for &fraction_bits in INVALID_FRACTIONS {
            let fraction = f32::from_bits(fraction_bits);

            assert_eq!(subject.linear(1, fraction), Err(Error::InvalidFraction), "capacity={capacity} age=1 f={fraction_bits:08x}",);

            check_history(&subject, &reference);

            assert_eq!(subject.linear(capacity, fraction), Err(Error::InvalidFraction), "capacity={capacity} age={capacity} f={fraction_bits:08x}",);

            check_history(&subject, &reference);

            let value = f32::from_bits(fraction_bits);
            subject.advance(value);
            reference.advance(value);
            check_history(&subject, &reference);
        }

        for &fraction_bits in INTERIOR_FRACTIONS {
            assert_eq!(
                subject.linear(capacity, f32::from_bits(fraction_bits)),
                Err(Error::InvalidAge),
                "capacity={capacity} age={capacity} f={fraction_bits:08x}",
            );

            check_history(&subject, &reference);
        }

        for &fraction_bits in ZERO_FRACTIONS {
            let expected = reference.integer(capacity).unwrap();

            bits_equal(subject.linear(capacity, f32::from_bits(fraction_bits)).unwrap(), expected, capacity);

            check_history(&subject, &reference);
        }
    }
}

#[test]
fn unordered_repeated_reads_leave_history_and_future_unchanged() {
    for &capacity in &[1_usize, 2, 3, 8, 13, 31, 64, 129] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = Reference::new(capacity).unwrap();
        let mut sequence = Sequence::new(0x92f1_0b37_469a_1de5 ^ capacity as u64);

        for step in 0..(3 * capacity + 11) {
            for _ in 0..23 {
                let age = 1 + sequence.index(capacity);
                let expected = reference.integer(age).unwrap();

                bits_equal(subject.integer(age).unwrap(), expected, age);
                bits_equal(subject.integer(age).unwrap(), expected, age);

                if age < capacity {
                    let fraction = sequence.interior();
                    check_interior(&subject, &reference, age, fraction);
                    check_interior(&subject, &reference, age, fraction);
                }
            }

            let value = if step % 3 == 0 { f32::from_bits(SAMPLE_BITS[sequence.index(SAMPLE_BITS.len())]) } else { sequence.sample() };

            subject.advance(value);
            reference.advance(value);
        }

        check_history(&subject, &reference);
    }
}

#[test]
fn every_adjacent_logical_pair_is_checked_across_wrap() {
    for &capacity in &[2_usize, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 33] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = Reference::new(capacity).unwrap();

        for step in 0..(4 * capacity + 3) {
            let value = f32::from_bits(SAMPLE_BITS[(step * 17 + 9) % SAMPLE_BITS.len()]);
            subject.advance(value);
            reference.advance(value);

            for age in (1..capacity).rev() {
                for &fraction_bits in INTERIOR_FRACTIONS {
                    check_interior(&subject, &reference, age, f32::from_bits(fraction_bits));
                }
            }

            check_history(&subject, &reference);
        }
    }
}

#[test]
fn ordered_interiors_match_literal_results() {
    let mut storage = poisoned_storage(2);
    let mut subject = Subject::new(&mut storage).unwrap();

    for &(a_bits, b_bits, f_bits, expected_bits) in LITERAL_RESULTS {
        let a = f32::from_bits(a_bits);
        let b = f32::from_bits(b_bits);
        let f = f32::from_bits(f_bits);

        assert_eq!(ordered_interior(a, b, f).to_bits(), expected_bits, "oracle a={a_bits:08x} b={b_bits:08x} f={f_bits:08x}",);

        load_pair(&mut subject, a, b);

        assert_eq!(subject.linear(1, f).unwrap().to_bits(), expected_bits, "subject a={a_bits:08x} b={b_bits:08x} f={f_bits:08x}",);
    }
}

#[test]
fn directed_ordered_interior_parity() {
    let mut storage = poisoned_storage(5);
    let mut subject = Subject::new(&mut storage).unwrap();

    for &(a_bits, b_bits, f_bits) in DIRECTED_INTERIORS {
        let a = f32::from_bits(a_bits);
        let b = f32::from_bits(b_bits);
        let f = f32::from_bits(f_bits);

        load_pair(&mut subject, a, b);
        let actual = subject.linear(1, f).unwrap();

        interior_equal(actual, ordered_interior(a, b, f), a, b, f);
    }
}

#[test]
fn exceptional_and_finite_cartesian_ordered_parity() {
    let mut storage = poisoned_storage(3);
    let mut subject = Subject::new(&mut storage).unwrap();

    for &a_bits in SAMPLE_BITS {
        for &b_bits in SAMPLE_BITS {
            let a = f32::from_bits(a_bits);
            let b = f32::from_bits(b_bits);

            load_pair(&mut subject, a, b);

            for &f_bits in INTERIOR_FRACTIONS {
                let f = f32::from_bits(f_bits);
                let actual = subject.linear(1, f).unwrap();

                interior_equal(actual, ordered_interior(a, b, f), a, b, f);
            }

            assert_eq!(subject.integer(1).unwrap().to_bits(), a_bits);
            assert_eq!(subject.integer(2).unwrap().to_bits(), b_bits);
        }
    }
}

#[test]
fn generated_full_bit_range_ordered_parity() {
    let mut storage = poisoned_storage(17);
    let mut subject = Subject::new(&mut storage).unwrap();
    let mut sequence = Sequence::new(0x7869_4bde_52a0_713f);

    for index in 0..80_000 {
        let a = sequence.sample();
        let b = sequence.sample();
        let f = if index % 2 == 0 { sequence.interior() } else { f32::from_bits(INTERIOR_FRACTIONS[sequence.index(INTERIOR_FRACTIONS.len())]) };

        load_pair(&mut subject, a, b);
        let actual = subject.linear(1, f).unwrap();
        interior_equal(actual, ordered_interior(a, b, f), a, b, f);
    }
}

#[test]
fn mathematical_accuracy_directed_cases() {
    let mut storage = poisoned_storage(7);
    let mut subject = Subject::new(&mut storage).unwrap();

    for &(a_bits, b_bits, f_bits) in DIRECTED_INTERIORS {
        let a = f32::from_bits(a_bits);
        let b = f32::from_bits(b_bits);

        if exact_accuracy::applies(a, b) {
            load_pair(&mut subject, a, b);
            check_accuracy(&subject, a, b, f32::from_bits(f_bits));
        }
    }
}

#[test]
fn mathematical_accuracy_magnitude_grid_and_signs() {
    let mut storage = poisoned_storage(3);
    let mut subject = Subject::new(&mut storage).unwrap();

    for &a_magnitude in ACCURACY_MAGNITUDES {
        for &b_magnitude in ACCURACY_MAGNITUDES {
            for sign_pair in 0_u32..4 {
                let a = f32::from_bits(a_magnitude | ((sign_pair & 1) << 31));
                let b = f32::from_bits(b_magnitude | ((sign_pair >> 1) << 31));

                load_pair(&mut subject, a, b);

                for &f_bits in INTERIOR_FRACTIONS {
                    check_accuracy(&subject, a, b, f32::from_bits(f_bits));
                }
            }
        }
    }
}

#[test]
fn mathematical_accuracy_subnormal_rounding_and_cancellation() {
    let mut storage = poisoned_storage(2);
    let mut subject = Subject::new(&mut storage).unwrap();

    let fractions = [0x0000_0001, 0x3300_0000, 0x3e80_0000, 0x3eff_ffff, 0x3f00_0000, 0x3f00_0001, 0x3f40_0000, 0x3f7f_ffff];

    for magnitude in 0_u32..=1024 {
        for other in [magnitude, magnitude.saturating_sub(1), magnitude + 1, 0x007f_ffff - magnitude, 0x0080_0000 + magnitude] {
            for sign in [0_u32, 0x8000_0000] {
                let a = f32::from_bits(magnitude | sign);
                let b = f32::from_bits(other | (sign ^ 0x8000_0000));
                load_pair(&mut subject, a, b);

                for &f_bits in &fractions {
                    check_accuracy(&subject, a, b, f32::from_bits(f_bits));
                }
            }
        }
    }
}

#[test]
fn mathematical_accuracy_cancellation_across_exponents() {
    let mut storage = poisoned_storage(5);
    let mut subject = Subject::new(&mut storage).unwrap();

    for exponent in 0_u32..=253 {
        for mantissa in [1_u32, 2, 0x003f_ffff, 0x0040_0000, 0x007f_fffe] {
            let magnitude = (exponent << 23) | mantissa;

            for other in [magnitude - 1, magnitude, magnitude + 1] {
                for sign in [0_u32, 0x8000_0000] {
                    let a = f32::from_bits(magnitude | sign);
                    let b = f32::from_bits(other | (sign ^ 0x8000_0000));

                    load_pair(&mut subject, a, b);

                    for f_bits in [0x3eff_fffe, 0x3eff_ffff, 0x3f00_0000, 0x3f00_0001, 0x3f00_0002] {
                        check_accuracy(&subject, a, b, f32::from_bits(f_bits));
                    }
                }
            }
        }
    }
}

#[test]
fn mathematical_accuracy_generated_finite_pairs() {
    let mut storage = poisoned_storage(11);
    let mut subject = Subject::new(&mut storage).unwrap();
    let mut sequence = Sequence::new(0xc79a_3261_4f05_b8ed);

    for iteration in 0..100_000 {
        let a = sequence.bounded_sample();
        let b = sequence.bounded_sample();
        let f = match iteration % 4 {
            0 => sequence.interior(),
            1 => f32::from_bits(1 + sequence.word() % 0x007f_ffff),
            2 => f32::from_bits(0x3f00_0000 + sequence.word() % 0x0080_0000),
            _ => f32::from_bits(INTERIOR_FRACTIONS[sequence.index(INTERIOR_FRACTIONS.len())]),
        };

        load_pair(&mut subject, a, b);
        check_accuracy(&subject, a, b, f);
    }
}

#[test]
fn mathematical_accuracy_applies_at_noninitial_ages() {
    for &capacity in &[3_usize, 8, 17, 65, 257] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = Reference::new(capacity).unwrap();
        let mut sequence = Sequence::new(0x12ab_37ec_a904_65df ^ capacity as u64);

        for _ in 0..(4 * capacity + 19) {
            let sample = sequence.bounded_sample();
            subject.advance(sample);
            reference.advance(sample);

            for _ in 0..9 {
                let age = 1 + sequence.index(capacity - 1);
                let a = reference.integer(age).unwrap();
                let b = reference.integer(age + 1).unwrap();
                let f = sequence.interior();
                let result = subject.linear(age, f).unwrap();

                assert!(
                    exact_accuracy::within_bound(a, b, f, result),
                    "capacity={capacity} age={age} a={:08x} b={:08x} f={:08x} result={:08x}",
                    a.to_bits(),
                    b.to_bits(),
                    f.to_bits(),
                    result.to_bits(),
                );
            }
        }
    }
}

#[test]
fn deterministic_mixed_trace_matches_chronological_history() {
    for &capacity in &[1_usize, 2, 3, 7, 16, 23, 64, 101, 256, 509, 1024, 1031] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = Reference::new(capacity).unwrap();
        let mut sequence = Sequence::new(0x378a_f61b_5c90_e24d ^ capacity as u64);

        for step in 0..12_000 {
            match sequence.word() % 32 {
                0 if step % 11 == 0 => {
                    subject.reset();
                    reference.reset();
                    check_history(&subject, &reference);
                }
                1..=5 => {
                    let age = 1 + sequence.index(capacity);
                    let expected = reference.integer(age).unwrap();
                    bits_equal(subject.integer(age).unwrap(), expected, age);
                }
                6..=10 if capacity > 1 => {
                    let age = 1 + sequence.index(capacity - 1);
                    check_interior(&subject, &reference, age, sequence.interior());
                }
                11 => {
                    let age = invalid_ages(capacity)[sequence.index(5)];

                    assert_eq!(subject.integer(age), Err(Error::InvalidAge));
                    assert_eq!(subject.linear(age, 0.5), Err(Error::InvalidAge));
                    assert_eq!(subject.linear(age, f32::NAN), Err(Error::InvalidAge));
                    assert_eq!(subject.capacity(), capacity);
                }
                12 => {
                    let age = 1 + sequence.index(capacity);
                    let fraction = f32::from_bits(INVALID_FRACTIONS[sequence.index(INVALID_FRACTIONS.len())]);

                    assert_eq!(subject.linear(age, fraction), Err(Error::InvalidFraction),);

                    assert_eq!(subject.capacity(), capacity);
                }

                13 => {
                    let age = 1 + sequence.index(capacity);
                    let fraction = f32::from_bits(ZERO_FRACTIONS[sequence.index(2)]);
                    let expected = reference.integer(age).unwrap();
                    bits_equal(subject.linear(age, fraction).unwrap(), expected, age);
                }
                _ => {
                    let value = if step % 5 == 0 { f32::from_bits(SAMPLE_BITS[sequence.index(SAMPLE_BITS.len())]) } else { sequence.sample() };

                    subject.advance(value);
                    reference.advance(value);
                }
            }

            if step % 211 == 0 {
                check_history(&subject, &reference);
            }
        }

        check_history(&subject, &reference);
    }
}

#[test]
fn long_run_wrap_preserves_recent_samples() {
    for &capacity in &[1_usize, 3, 8, 17, 64, 127] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = Reference::new(capacity).unwrap();
        let mut sequence = Sequence::new(0x9c28_350a_7bd1_e46f ^ capacity as u64);

        for step in 0..200_000 {
            let value = sequence.sample();
            subject.advance(value);
            reference.advance(value);

            if step % 997 == 0 {
                check_history(&subject, &reference);

                if capacity > 1 {
                    check_interior(&subject, &reference, capacity - 1, 0.5);
                }
            }
        }

        check_history(&subject, &reference);
    }
}

#[test]
fn large_power_of_two_and_irregular_windows() {
    for &capacity in &[4096_usize, 4099, 16384, 16411] {
        let mut storage = poisoned_storage(capacity);
        let mut subject = Subject::new(&mut storage).unwrap();
        assert_eq!(subject.capacity(), capacity);

        let mut stream = Vec::with_capacity(2 * capacity + 13);

        for index in 0..(2 * capacity + 13) {
            let bits = 0x3e00_0000 + index as u32;
            subject.advance(f32::from_bits(bits));
            stream.push(bits);

            for age in [1, 2, capacity / 2, capacity - 1, capacity] {
                let expected = if age <= stream.len() { stream[stream.len() - age] } else { 0 };

                assert_eq!(subject.integer(age).unwrap().to_bits(), expected);
            }
        }

        for age in 1..=capacity {
            let expected = stream[stream.len() - age];
            assert_eq!(subject.integer(age).unwrap().to_bits(), expected);
        }

        subject.reset();
        assert_eq!(subject.capacity(), capacity);

        for age in 1..=capacity {
            assert_eq!(subject.integer(age).unwrap().to_bits(), 0);
        }

        let beyond = capacity.checked_add(1).unwrap();

        assert_eq!(subject.integer(beyond), Err(Error::InvalidAge));
        assert_eq!(subject.linear(beyond, 0.0), Err(Error::InvalidAge));
        assert_eq!(subject.linear(beyond, -0.0), Err(Error::InvalidAge));

        for index in 0..capacity {
            subject.advance(f32::from_bits(0x3f00_0000 + index as u32));
        }

        assert_eq!(subject.integer(capacity).unwrap().to_bits(), 0x3f00_0000,);

        subject.advance(f32::from_bits(0x8000_0001));

        assert_eq!(subject.integer(capacity).unwrap().to_bits(), 0x3f00_0001,);

        assert_eq!(subject.integer(beyond), Err(Error::InvalidAge));
        assert_eq!(subject.capacity(), capacity);
    }
}

#[test]
fn capacity_reports_original_slice_length_through_state_changes() {
    for &capacity in CAPACITIES {
        let mut storage = poisoned_storage(capacity);
        let original_length = storage.len();
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = Reference::new(original_length).unwrap();

        assert_eq!(subject.capacity(), original_length);
        assert_eq!(subject.capacity(), original_length);

        for step in 0..(3 * original_length + 5) {
            let value = f32::from_bits(SAMPLE_BITS[(step * 13 + 7) % SAMPLE_BITS.len()]);

            assert_eq!(subject.capacity(), original_length);

            subject.advance(value);
            reference.advance(value);

            assert_eq!(subject.capacity(), original_length);

            let oldest = reference.integer(original_length).unwrap();

            bits_equal(subject.integer(original_length).unwrap(), oldest, original_length);

            for &fraction_bits in ZERO_FRACTIONS {
                bits_equal(subject.linear(original_length, f32::from_bits(fraction_bits)).unwrap(), oldest, original_length);
            }

            assert_eq!(subject.linear(original_length, 0.5), Err(Error::InvalidAge),);

            assert_eq!(subject.linear(original_length, f32::NAN), Err(Error::InvalidFraction),);

            assert_eq!(subject.linear(usize::MAX, f32::NAN), Err(Error::InvalidAge),);

            assert_eq!(subject.capacity(), original_length);
        }

        check_history(&subject, &reference);

        subject.reset();
        reference.reset();

        assert_eq!(subject.capacity(), original_length);
        check_silence(&subject, original_length);

        subject.reset();

        assert_eq!(subject.capacity(), original_length);
        check_history(&subject, &reference);

        for index in 0..=original_length {
            let value = f32::from_bits(0x3f00_0000 + index as u32);

            subject.advance(value);
            reference.advance(value);

            assert_eq!(subject.capacity(), original_length);
        }

        check_history(&subject, &reference);
    }
}
