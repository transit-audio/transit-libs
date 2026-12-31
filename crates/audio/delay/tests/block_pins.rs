#![forbid(unsafe_code)]

#[path = "oracle/block_reference.rs"]
mod block_reference;

use block_reference::Chronology;
use transit_audio_delay::{Error, History};

// Provisional block binding.
// The reviewed G1 calls are used directly everywhere else.
mod binding {
    use transit_audio_delay::{Error, History};

    pub fn append(history: &mut History<'_>, input: &[f32]) {
        history.append(input);
    }

    pub fn read(history: &History<'_>, newest: usize, destination: &mut [f32]) -> Result<(), Error> {
        history.read_block(newest, destination)
    }
}

const SMALL_LIMIT: usize = 65;
const SMALL_INPUT: usize = 211;
const SMALL_OUTPUT: usize = 137;

const CAPACITIES: &[usize] = &[1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65];

const EXCEPTIONAL_BITS: &[u32] = &[
    0x0000_0000,
    0x8000_0000,
    0x0000_0001,
    0x8000_0001,
    0x0000_0003,
    0x8000_0003,
    0x007f_ffff,
    0x807f_ffff,
    0x0080_0000,
    0x8080_0000,
    0x0080_0001,
    0x8080_0001,
    0x3eff_ffff,
    0x3f00_0000,
    0xbf00_0000,
    0x3f80_0000,
    0xbf80_0000,
    0x3f80_0001,
    0xbf80_0001,
    0x7eff_ffff,
    0xfeff_ffff,
    0x7f7f_ffff,
    0xff7f_ffff,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0000,
    0xffc0_0000,
    0x7fc1_2345,
    0xffc5_4321,
    0x7f80_0001,
    0xff80_0001,
    0x7fbf_ffff,
    0xffbf_ffff,
    0x7fff_ffff,
    0xffff_ffff,
];

const INTERIOR_PHASES: &[u32] =
    &[0x0000_0001, 0x007f_ffff, 0x3300_0000, 0x3300_0001, 0x3e80_0000, 0x3eff_ffff, 0x3f00_0000, 0x3f00_0001, 0x3f7f_ffff];

const INVALID_PHASES: &[u32] = &[0x8000_0001, 0xbf80_0000, 0x3f80_0000, 0x3f80_0001, 0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0xff80_0001];

const POISON: u32 = 0x7fc4_8123;

struct Sequence {
    state: u64,
}

impl Sequence {
    fn new(seed: u64) -> Self {
        assert_ne!(seed, 0);
        Self { state: seed }
    }

    fn word(&mut self) -> u32 {
        let mut value = self.state;

        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;

        self.state = value;

        (value ^ (value >> 32)) as u32
    }

    fn index(&mut self, count: usize) -> usize {
        assert_ne!(count, 0);
        self.word() as usize % count
    }

    fn sample(&mut self) -> f32 {
        f32::from_bits(self.word())
    }
}

fn fill_samples(samples: &mut [f32], sequence: &mut Sequence) {
    for (index, slot) in samples.iter_mut().enumerate() {
        let bits = match index % 5 {
            0 => EXCEPTIONAL_BITS[sequence.index(EXCEPTIONAL_BITS.len())],
            1 => 0x3f00_0000 | (sequence.word() & 0x007f_ffff),
            2 => 0x8000_0000 | (sequence.word() & 0x007f_ffff),
            _ => sequence.word(),
        };

        *slot = f32::from_bits(bits);
    }
}

fn poison_word(index: usize, salt: u32) -> u32 {
    let varying = (index as u32).wrapping_mul(0x9e37_79b9).wrapping_add(salt);

    match index % 6 {
        0 => 0x8000_0000,
        1 => 0x7f80_0001,
        2 => 0xffc5_4321,
        3 => 0x0000_0001,
        4 => 0xff80_0000,
        _ => varying,
    }
}

fn fill_poison(output: &mut [f32], salt: u32) {
    for (index, slot) in output.iter_mut().enumerate() {
        *slot = f32::from_bits(poison_word(index, salt));
    }
}

fn assert_poison(output: &[f32], salt: u32) {
    for (index, &sample) in output.iter().enumerate() {
        assert_eq!(sample.to_bits(), poison_word(index, salt), "rejected destination changed at index={index}",);
    }
}

fn append_all(block: &mut History<'_>, singles: &mut History<'_>, model: &mut Chronology<'_>, input: &[f32]) {
    binding::append(block, input);

    for &sample in input {
        singles.advance(sample);
    }

    model.append(input);
}

fn advance_all(block: &mut History<'_>, singles: &mut History<'_>, model: &mut Chronology<'_>, sample: f32) {
    block.advance(sample);
    singles.advance(sample);
    model.advance(sample);
}

fn reset_all(block: &mut History<'_>, singles: &mut History<'_>, model: &mut Chronology<'_>) {
    block.reset();
    singles.reset();
    model.reset();
}

fn check_linear_value(actual: f32, expected: f32, age: usize, phase: f32) {
    if expected.is_nan() {
        assert!(actual.is_nan(), "expected interior NaN age={age} phase={:08x}", phase.to_bits(),);
    } else {
        assert_eq!(actual.to_bits(), expected.to_bits(), "age={age} phase={:08x}", phase.to_bits(),);
    }
}

fn check_integer_state(block: &History<'_>, singles: &History<'_>, model: &Chronology<'_>) {
    let capacity = model.capacity();

    assert_eq!(block.capacity(), capacity);
    assert_eq!(singles.capacity(), capacity);

    for age in 1..=capacity {
        let expected = model.integer_bits(age).unwrap();

        assert_eq!(block.read(age).unwrap().to_bits(), expected, "block history capacity={capacity} age={age}",);

        assert_eq!(singles.read(age).unwrap().to_bits(), expected, "single history capacity={capacity} age={age}",);
    }

    for invalid in [0, capacity + 1, usize::MAX - 1, usize::MAX] {
        assert_eq!(block.read(invalid), Err(Error::InvalidAge));
        assert_eq!(singles.read(invalid), Err(Error::InvalidAge));
    }
}

fn check_full_state(block: &History<'_>, singles: &History<'_>, model: &Chronology<'_>) {
    check_integer_state(block, singles, model);

    let capacity = model.capacity();

    for age in 1..=capacity {
        let expected = model.integer_bits(age).unwrap();

        for phase in [0.0_f32, -0.0_f32] {
            assert_eq!(block.read_linear(age, phase).unwrap().to_bits(), expected,);

            assert_eq!(singles.read_linear(age, phase).unwrap().to_bits(), expected,);
        }

        for &phase_bits in INTERIOR_PHASES {
            let phase = f32::from_bits(phase_bits);

            if age == capacity {
                assert_eq!(block.read_linear(age, phase), Err(Error::InvalidAge),);

                assert_eq!(singles.read_linear(age, phase), Err(Error::InvalidAge),);
            } else {
                let expected = model.linear(age, phase).unwrap();

                check_linear_value(block.read_linear(age, phase).unwrap(), expected, age, phase);

                check_linear_value(singles.read_linear(age, phase).unwrap(), expected, age, phase);
            }
        }

        for &phase_bits in INVALID_PHASES {
            let phase = f32::from_bits(phase_bits);

            assert_eq!(block.read_linear(age, phase), Err(Error::InvalidFraction),);

            assert_eq!(singles.read_linear(age, phase), Err(Error::InvalidFraction),);
        }
    }

    for age in [0, capacity + 1, usize::MAX - 1, usize::MAX] {
        for &phase_bits in INVALID_PHASES {
            let phase = f32::from_bits(phase_bits);

            assert_eq!(block.read_linear(age, phase), Err(Error::InvalidAge),);

            assert_eq!(singles.read_linear(age, phase), Err(Error::InvalidAge),);
        }
    }

    assert_eq!(block.capacity(), capacity);
    assert_eq!(singles.capacity(), capacity);
}

fn check_read(
    block: &History<'_>,
    singles: &History<'_>,
    model: &Chronology<'_>,
    newest: usize,
    destination: &mut [f32],
    expected: &mut [u32],
    salt: u32,
) {
    assert_eq!(destination.len(), expected.len());

    fill_poison(destination, salt);

    let valid = model.read(newest, expected);
    let result = binding::read(block, newest, destination);

    if !valid {
        assert_eq!(result, Err(Error::InvalidAge), "capacity={} newest={newest} count={}", model.capacity(), destination.len(),);

        assert_poison(destination, salt);
        return;
    }

    assert_eq!(result, Ok(()), "capacity={} newest={newest} count={}", model.capacity(), destination.len(),);

    let count = destination.len();

    for index in 0..count {
        let age = newest + (count - 1 - index);
        let from_single = singles.read(age).unwrap().to_bits();
        let from_block = block.read(age).unwrap().to_bits();
        let actual = destination[index].to_bits();

        assert_eq!(actual, expected[index], "chronology capacity={} newest={newest} count={count} index={index}", model.capacity(),);

        assert_eq!(actual, from_single, "single age={age} newest={newest} count={count} index={index}",);

        assert_eq!(actual, from_block, "block age={age} newest={newest} count={count} index={index}",);
    }
}

fn check_small_read(block: &History<'_>, singles: &History<'_>, model: &Chronology<'_>, newest: usize, count: usize) {
    assert!(count <= SMALL_OUTPUT);

    let mut destination = [0.0_f32; SMALL_OUTPUT + 4];
    let mut expected = [0_u32; SMALL_OUTPUT];

    let salt = 0x96a5_3147 ^ newest as u32 ^ count as u32;

    fill_poison(&mut destination, salt);

    check_read(block, singles, model, newest, &mut destination[2..2 + count], &mut expected[..count], salt ^ 0x57a8_21cd);

    for index in [0, 1, count + 2, count + 3] {
        assert_eq!(destination[index].to_bits(), poison_word(index, salt), "destination guard index={index}",);
    }
}

fn check_every_extent(block: &History<'_>, singles: &History<'_>, model: &Chronology<'_>) {
    let capacity = model.capacity();

    assert!(capacity <= SMALL_LIMIT);

    for newest in 1..=capacity {
        let available = capacity - newest + 1;

        for count in 0..=available {
            check_small_read(block, singles, model, newest, count);
        }

        check_small_read(block, singles, model, newest, available + 1);
        check_small_read(block, singles, model, newest, capacity + 1);
    }

    for newest in [0, capacity + 1, capacity + 2, usize::MAX - 1, usize::MAX] {
        for count in [0, 1, 2, capacity, capacity + 1] {
            check_small_read(block, singles, model, newest, count);
        }
    }

    check_full_state(block, singles, model);
}

#[test]
fn block_startup_is_silent_for_every_valid_age_and_extent() {
    for &capacity in CAPACITIES {
        let mut block_storage = [f32::from_bits(0xff80_0001); SMALL_LIMIT];
        let mut single_storage = [f32::from_bits(0x7fc5_4321); SMALL_LIMIT];
        let mut model_storage = [0xffff_ffff; SMALL_LIMIT];

        let block = History::new(&mut block_storage[..capacity]).unwrap();
        let singles = History::new(&mut single_storage[..capacity]).unwrap();
        let model = Chronology::new(&mut model_storage[..capacity]);

        check_every_extent(&block, &singles, &model);
    }
}

#[test]
fn literal_order_and_delay_examples() {
    let mut storage = [f32::from_bits(POISON); 7];
    let mut history = History::new(&mut storage).unwrap();

    let first = [f32::from_bits(11), f32::from_bits(22), f32::from_bits(33)];

    binding::append(&mut history, &first);

    let mut all = [f32::from_bits(POISON); 7];

    binding::read(&history, 1, &mut all).unwrap();

    assert_eq!(all.map(f32::to_bits), [0, 0, 0, 0, 11, 22, 33]);

    let second = [f32::from_bits(44), f32::from_bits(55), f32::from_bits(66), f32::from_bits(77)];

    binding::append(&mut history, &second);

    let mut immediate = [0.0_f32; 4];
    let mut delayed = [0.0_f32; 4];
    let mut oldest = [0.0_f32; 4];

    binding::read(&history, 1, &mut immediate).unwrap();
    binding::read(&history, 2, &mut delayed).unwrap();
    binding::read(&history, 4, &mut oldest).unwrap();

    assert_eq!(immediate.map(f32::to_bits), [44, 55, 66, 77]);
    assert_eq!(delayed.map(f32::to_bits), [33, 44, 55, 66]);
    assert_eq!(oldest.map(f32::to_bits), [11, 22, 33, 44]);

    let mut rejected = [f32::from_bits(POISON); 4];

    assert_eq!(binding::read(&history, 5, &mut rejected), Err(Error::InvalidAge),);

    assert_eq!(rejected.map(f32::to_bits), [POISON; 4]);

    binding::read(&history, 1, &mut all).unwrap();

    assert_eq!(all.map(f32::to_bits), [11, 22, 33, 44, 55, 66, 77]);

    history.advance(f32::from_bits(88));

    binding::read(&history, 1, &mut all).unwrap();

    assert_eq!(all.map(f32::to_bits), [22, 33, 44, 55, 66, 77, 88]);
}

#[test]
fn singleton_empty_and_oversized_appends_preserve_latest_bits() {
    let mut block_storage = [f32::from_bits(POISON); 1];
    let mut single_storage = [f32::from_bits(0xff80_0001); 1];
    let mut model_storage = [0_u32; 1];

    let mut block = History::new(&mut block_storage).unwrap();
    let mut singles = History::new(&mut single_storage).unwrap();
    let mut model = Chronology::new(&mut model_storage);

    let mut input = [0.0_f32; SMALL_INPUT];

    for (index, slot) in input.iter_mut().enumerate() {
        *slot = f32::from_bits(EXCEPTIONAL_BITS[index % EXCEPTIONAL_BITS.len()]);
    }

    for count in 0..=input.len() {
        append_all(&mut block, &mut singles, &mut model, &input[..count]);

        check_small_read(&block, &singles, &model, 1, 0);
        check_small_read(&block, &singles, &model, 1, 1);
        check_small_read(&block, &singles, &model, 1, 2);
        check_small_read(&block, &singles, &model, 0, 0);
        check_small_read(&block, &singles, &model, usize::MAX, 0);

        if count != 0 {
            assert_eq!(block.read(1).unwrap().to_bits(), input[count - 1].to_bits(),);
        }

        check_full_state(&block, &singles, &model);
    }

    reset_all(&mut block, &mut singles, &mut model);
    check_every_extent(&block, &singles, &model);
}

#[test]
fn every_extent_after_partial_full_and_oversized_appends() {
    for &capacity in &[2_usize, 3, 5, 8, 9, 16, 17, 31, 33, 65] {
        let mut block_storage = [f32::from_bits(POISON); SMALL_LIMIT];
        let mut single_storage = [f32::from_bits(0xff80_0001); SMALL_LIMIT];
        let mut model_storage = [0_u32; SMALL_LIMIT];

        let mut block = History::new(&mut block_storage[..capacity]).unwrap();
        let mut singles = History::new(&mut single_storage[..capacity]).unwrap();
        let mut model = Chronology::new(&mut model_storage[..capacity]);

        let mut input = [0.0_f32; SMALL_INPUT];

        let mut sequence = Sequence::new(0x913a_b847_02de_65fc ^ capacity as u64);

        for count in [0, 1, capacity / 2, capacity - 1, capacity, capacity + 1, 2 * capacity + 3, 0, 3] {
            fill_samples(&mut input, &mut sequence);

            append_all(&mut block, &mut singles, &mut model, &input[..count]);

            check_every_extent(&block, &singles, &model);
        }

        reset_all(&mut block, &mut singles, &mut model);
        check_every_extent(&block, &singles, &model);
    }
}

#[test]
fn changed_initial_phases_cover_every_logical_position() {
    for &capacity in &[1_usize, 2, 3, 5, 8, 16, 17, 31, 33, 65] {
        let mut block_storage = [f32::from_bits(POISON); SMALL_LIMIT];
        let mut single_storage = [f32::from_bits(0xff80_0001); SMALL_LIMIT];
        let mut model_storage = [0_u32; SMALL_LIMIT];

        let mut block = History::new(&mut block_storage[..capacity]).unwrap();
        let mut singles = History::new(&mut single_storage[..capacity]).unwrap();
        let mut model = Chronology::new(&mut model_storage[..capacity]);

        let mut input = [0.0_f32; SMALL_INPUT];

        let mut sequence = Sequence::new(0x4e7a_2b05_98fc_163d ^ capacity as u64);

        for initial_phase in 0..capacity {
            for count in [0, 1, capacity.saturating_sub(1), capacity, capacity + 1, 2 * capacity + 5] {
                reset_all(&mut block, &mut singles, &mut model);

                for _ in 0..capacity + initial_phase {
                    advance_all(&mut block, &mut singles, &mut model, sequence.sample());
                }

                fill_samples(&mut input, &mut sequence);

                append_all(&mut block, &mut singles, &mut model, &input[..count]);

                check_integer_state(&block, &singles, &model);

                for newest in 1..=capacity {
                    let available = capacity - newest + 1;

                    check_small_read(&block, &singles, &model, newest, 1);
                    check_small_read(&block, &singles, &model, newest, available);
                    check_small_read(&block, &singles, &model, newest, available + 1);
                }

                advance_all(&mut block, &mut singles, &mut model, sequence.sample());

                check_integer_state(&block, &singles, &model);
            }
        }
    }
}

#[test]
fn exceptional_payloads_are_preserved_in_every_output_position() {
    for &capacity in &[1_usize, 2, 3, 7, 8, 17, 32, 35, 64, 65] {
        let mut block_storage = [f32::from_bits(POISON); SMALL_LIMIT];
        let mut single_storage = [f32::from_bits(0xff80_0001); SMALL_LIMIT];
        let mut model_storage = [0_u32; SMALL_LIMIT];

        let mut block = History::new(&mut block_storage[..capacity]).unwrap();
        let mut singles = History::new(&mut single_storage[..capacity]).unwrap();
        let mut model = Chronology::new(&mut model_storage[..capacity]);

        let mut input = [0.0_f32; SMALL_INPUT];

        for rotation in 0..EXCEPTIONAL_BITS.len() {
            for (index, slot) in input.iter_mut().enumerate() {
                *slot = f32::from_bits(EXCEPTIONAL_BITS[(index + rotation) % EXCEPTIONAL_BITS.len()]);
            }

            let count = capacity + rotation % (capacity + 1);

            append_all(&mut block, &mut singles, &mut model, &input[..count]);

            check_small_read(&block, &singles, &model, 1, capacity);
            check_small_read(&block, &singles, &model, 1, capacity);

            for age in 1..=capacity {
                check_small_read(&block, &singles, &model, age, 1);
            }

            check_full_state(&block, &singles, &model);
        }
    }
}

#[test]
fn changed_destinations_and_repeated_reads_reuse_the_same_history() {
    for &capacity in &[3_usize, 5, 8, 17, 32, 33, 65] {
        let mut block_storage = [f32::from_bits(POISON); SMALL_LIMIT];
        let mut single_storage = [f32::from_bits(0xff80_0001); SMALL_LIMIT];
        let mut model_storage = [0_u32; SMALL_LIMIT];

        let mut block = History::new(&mut block_storage[..capacity]).unwrap();
        let mut singles = History::new(&mut single_storage[..capacity]).unwrap();
        let mut model = Chronology::new(&mut model_storage[..capacity]);

        let mut sequence = Sequence::new(0xa65b_1320_97dc_e84f ^ capacity as u64);

        let mut input = [0.0_f32; SMALL_INPUT];
        let mut first = [0.0_f32; SMALL_LIMIT];
        let mut second = [0.0_f32; SMALL_LIMIT];
        let mut third = [0.0_f32; SMALL_LIMIT];
        let mut expected = [0_u32; SMALL_LIMIT];

        for iteration in 0..17 {
            fill_samples(&mut input, &mut sequence);

            let count = 1 + sequence.index(capacity - 2);

            append_all(&mut block, &mut singles, &mut model, &input[..count]);

            let first_age = 1;
            let second_age = 2;
            let third_age = capacity - count + 1;

            assert!(first_age < second_age);
            assert!(second_age < third_age);

            check_read(&block, &singles, &model, first_age, &mut first[..count], &mut expected[..count], iteration);

            let saved_first = first.map(f32::to_bits);

            check_read(&block, &singles, &model, third_age, &mut third[..count], &mut expected[..count], iteration + 31);

            let saved_third = third.map(f32::to_bits);

            check_read(&block, &singles, &model, second_age, &mut second[..count], &mut expected[..count], iteration + 59);

            assert_eq!(first.map(f32::to_bits), saved_first);
            assert_eq!(third.map(f32::to_bits), saved_third);

            let saved_second = second.map(f32::to_bits);

            for _ in 0..4 {
                binding::read(&block, first_age, &mut first[..count]).unwrap();
                binding::read(&block, second_age, &mut second[..count]).unwrap();
                binding::read(&block, third_age, &mut third[..count]).unwrap();

                assert_eq!(first.map(f32::to_bits), saved_first);
                assert_eq!(second.map(f32::to_bits), saved_second);
                assert_eq!(third.map(f32::to_bits), saved_third);
            }

            check_full_state(&block, &singles, &model);
        }
    }
}

#[test]
fn rejected_reads_preserve_destination_current_state_and_future_evolution() {
    for &capacity in &[1_usize, 2, 3, 7, 8, 17, 32, 65] {
        let cases = [
            (0, 0),
            (0, 1),
            (0, capacity),
            (capacity + 1, 0),
            (capacity + 1, 1),
            (usize::MAX - 1, 0),
            (usize::MAX - 1, 2),
            (usize::MAX, 0),
            (usize::MAX, 1),
            (usize::MAX, capacity + 1),
            (1, capacity + 1),
            (1, 2 * capacity + 3),
            (capacity, 2),
            (capacity, capacity + 1),
            (1 + capacity / 2, capacity - capacity / 2 + 1),
        ];

        for initial in [0, 1, capacity / 2, capacity, 2 * capacity + 3] {
            for &(newest, count) in &cases {
                let mut block_storage = [f32::from_bits(POISON); SMALL_LIMIT];
                let mut single_storage = [f32::from_bits(0xff80_0001); SMALL_LIMIT];
                let mut model_storage = [0_u32; SMALL_LIMIT];

                let mut block = History::new(&mut block_storage[..capacity]).unwrap();
                let mut singles = History::new(&mut single_storage[..capacity]).unwrap();
                let mut model = Chronology::new(&mut model_storage[..capacity]);

                let mut sequence = Sequence::new(0xc417_568d_a230_9bef ^ capacity as u64 ^ ((initial as u64) << 16));

                for _ in 0..initial {
                    advance_all(&mut block, &mut singles, &mut model, sequence.sample());
                }

                check_full_state(&block, &singles, &model);

                assert!(model.extent(newest, count).is_none());

                let mut output = [0.0_f32; SMALL_OUTPUT + 4];
                let salt = 0x52c9_7af1 ^ newest as u32 ^ count as u32;

                fill_poison(&mut output, salt);

                let before = output.map(f32::to_bits);

                assert_eq!(
                    binding::read(&block, newest, &mut output[2..2 + count]),
                    Err(Error::InvalidAge),
                    "capacity={capacity} initial={initial} newest={newest} count={count}",
                );

                assert_eq!(output.map(f32::to_bits), before);

                check_full_state(&block, &singles, &model);

                check_small_read(&block, &singles, &model, 1, capacity);

                for step in 0..capacity + 3 {
                    advance_all(&mut block, &mut singles, &mut model, sequence.sample());

                    check_integer_state(&block, &singles, &model);

                    let age = 1 + step % capacity;

                    check_small_read(&block, &singles, &model, age, capacity - age + 1);
                }

                let mut input = [0.0_f32; SMALL_INPUT];

                fill_samples(&mut input, &mut sequence);

                for length in [0, 1, capacity - 1, capacity + 1, 3] {
                    append_all(&mut block, &mut singles, &mut model, &input[..length]);

                    check_full_state(&block, &singles, &model);
                    check_small_read(&block, &singles, &model, 1, capacity);
                }

                assert_eq!(output.map(f32::to_bits), before);

                reset_all(&mut block, &mut singles, &mut model);

                check_full_state(&block, &singles, &model);
            }
        }
    }
}

#[test]
fn empty_append_and_empty_read_leave_future_history_unchanged() {
    for &capacity in CAPACITIES {
        let mut block_storage = [f32::from_bits(POISON); SMALL_LIMIT];
        let mut single_storage = [f32::from_bits(0xff80_0001); SMALL_LIMIT];
        let mut model_storage = [0_u32; SMALL_LIMIT];

        let mut block = History::new(&mut block_storage[..capacity]).unwrap();
        let mut singles = History::new(&mut single_storage[..capacity]).unwrap();
        let mut model = Chronology::new(&mut model_storage[..capacity]);

        let mut sequence = Sequence::new(0x5c76_091b_34ea_8df2 ^ capacity as u64);

        for step in 0..3 * capacity + 5 {
            binding::append(&mut block, &[]);

            for age in 1..=capacity {
                assert_eq!(binding::read(&block, age, &mut []), Ok(()));
            }

            for age in [0, capacity + 1, usize::MAX - 1, usize::MAX] {
                assert_eq!(binding::read(&block, age, &mut []), Err(Error::InvalidAge),);
            }

            check_integer_state(&block, &singles, &model);

            let sample = if step % 3 == 0 { f32::from_bits(EXCEPTIONAL_BITS[step % EXCEPTIONAL_BITS.len()]) } else { sequence.sample() };

            advance_all(&mut block, &mut singles, &mut model, sample);

            check_integer_state(&block, &singles, &model);
        }

        check_full_state(&block, &singles, &model);
    }
}

#[test]
fn mixed_single_block_reset_and_rejection_trace() {
    for &capacity in CAPACITIES {
        let mut block_storage = [f32::from_bits(POISON); SMALL_LIMIT];
        let mut single_storage = [f32::from_bits(0xff80_0001); SMALL_LIMIT];
        let mut model_storage = [0_u32; SMALL_LIMIT];

        let mut block = History::new(&mut block_storage[..capacity]).unwrap();
        let mut singles = History::new(&mut single_storage[..capacity]).unwrap();
        let mut model = Chronology::new(&mut model_storage[..capacity]);

        let mut sequence = Sequence::new(0xaf84_b391_75e2_604d ^ capacity as u64);
        let mut input = [0.0_f32; SMALL_INPUT];

        for step in 0..4000 {
            match sequence.word() % 24 {
                0 => {
                    reset_all(&mut block, &mut singles, &mut model);
                    check_full_state(&block, &singles, &model);
                }
                1..=5 => {
                    advance_all(&mut block, &mut singles, &mut model, sequence.sample());
                }
                6..=11 => {
                    let count = match sequence.word() % 7 {
                        0 => 0,
                        1 => 1,
                        2 => capacity - 1,
                        3 => capacity,
                        4 => capacity + 1,
                        5 => 2 * capacity + 1,
                        _ => sequence.index(SMALL_INPUT + 1),
                    };

                    fill_samples(&mut input[..count], &mut sequence);

                    append_all(&mut block, &mut singles, &mut model, &input[..count]);
                }
                12..=16 => {
                    let newest = 1 + sequence.index(capacity);
                    let count = sequence.index(capacity - newest + 2);

                    check_small_read(&block, &singles, &model, newest, count);
                    check_small_read(&block, &singles, &model, newest, count);
                }
                17 => {
                    let newest = 1 + sequence.index(capacity);
                    let unavailable = capacity - newest + 2;

                    check_small_read(&block, &singles, &model, newest, unavailable);
                }
                18 => {
                    let ages = [0, capacity + 1, usize::MAX - 1, usize::MAX];
                    let newest = ages[sequence.index(ages.len())];
                    let count = sequence.index(capacity + 2);

                    check_small_read(&block, &singles, &model, newest, count);
                }
                19 => {
                    let age = 1 + sequence.index(capacity);
                    let expected = model.integer_bits(age).unwrap();

                    assert_eq!(block.read(age).unwrap().to_bits(), expected);
                    assert_eq!(singles.read(age).unwrap().to_bits(), expected);
                }
                20 if capacity > 1 => {
                    let age = 1 + sequence.index(capacity - 1);
                    let phase = f32::from_bits(INTERIOR_PHASES[sequence.index(INTERIOR_PHASES.len())]);

                    let expected = model.linear(age, phase).unwrap();

                    check_linear_value(block.read_linear(age, phase).unwrap(), expected, age, phase);

                    check_linear_value(singles.read_linear(age, phase).unwrap(), expected, age, phase);
                }
                21 => {
                    let age = 1 + sequence.index(capacity);
                    let phase = f32::from_bits(INVALID_PHASES[sequence.index(INVALID_PHASES.len())]);

                    assert_eq!(block.read_linear(age, phase), Err(Error::InvalidFraction),);
                }
                22 => {
                    check_small_read(&block, &singles, &model, 1, capacity);
                }
                _ => {
                    binding::append(&mut block, &[]);

                    assert_eq!(binding::read(&block, capacity, &mut []), Ok(()),);
                }
            }

            check_integer_state(&block, &singles, &model);

            if step % 97 == 0 {
                check_full_state(&block, &singles, &model);
            }
        }

        check_every_extent(&block, &singles, &model);
    }
}

const LARGE_LIMIT: usize = 8193;
const LARGE_FRAMES: usize = 4096;

fn delayed_newest(delay: usize, count: usize, capacity: usize) -> Option<usize> {
    let required = delay.checked_add(count)?;
    let newest = delay.checked_add(1)?;

    if required > capacity || newest > capacity { None } else { Some(newest) }
}

fn check_large_cell(capacity: usize, frames: usize, prefix: usize, delay: usize, taps: usize) {
    assert!((1..=LARGE_LIMIT).contains(&capacity));
    assert!((1..=LARGE_FRAMES).contains(&frames));
    assert!(taps == 1 || taps == 3);

    let mut block_storage = [f32::from_bits(POISON); LARGE_LIMIT];
    let mut single_storage = [f32::from_bits(0xff80_0001); LARGE_LIMIT];
    let mut model_storage = [0_u32; LARGE_LIMIT];

    let mut block = History::new(&mut block_storage[..capacity]).unwrap();
    let mut singles = History::new(&mut single_storage[..capacity]).unwrap();
    let mut model = Chronology::new(&mut model_storage[..capacity]);

    let mut sequence = Sequence::new(0x67ba_1425_f8c3_09de ^ capacity as u64 ^ ((frames as u64) << 16) ^ ((prefix as u64) << 32));

    let mut initial = [0.0_f32; LARGE_LIMIT];
    let mut input = [0.0_f32; LARGE_FRAMES];

    let mut remaining = prefix;

    while remaining != 0 {
        let length = remaining.min(initial.len());

        fill_samples(&mut initial[..length], &mut sequence);

        append_all(&mut block, &mut singles, &mut model, &initial[..length]);

        remaining -= length;
    }

    fill_samples(&mut input[..frames], &mut sequence);

    append_all(&mut block, &mut singles, &mut model, &input[..frames]);

    check_integer_state(&block, &singles, &model);

    let mut outputs = [[0.0_f32; LARGE_FRAMES]; 3];
    let mut expected = [0_u32; LARGE_FRAMES];

    let mut successful = 0;

    for (tap, destination) in outputs.iter_mut().enumerate().take(taps) {
        let effective_delay = delay.checked_add(tap).unwrap();
        let newest = effective_delay.checked_add(1).unwrap();

        let feasible = delayed_newest(effective_delay, frames, capacity);

        assert_eq!(feasible.is_some(), model.extent(newest, frames).is_some(),);

        check_read(&block, &singles, &model, newest, &mut destination[..frames], &mut expected[..frames], 0x8f2d_36a1 ^ tap as u32);

        if feasible.is_some() {
            successful += 1;

            if effective_delay == 0 {
                for index in 0..frames {
                    assert_eq!(destination[index].to_bits(), input[index].to_bits(),);
                }
            }
        }
    }

    let required = delay.checked_add(frames).and_then(|value| value.checked_add(taps - 1));

    let all_feasible = required.is_some_and(|needed| needed <= capacity);

    assert_eq!(successful == taps, all_feasible);

    if taps == 3 && capacity < frames + 2 {
        assert!(successful < 3);
    }

    for tap in (0..taps).rev() {
        let newest = delay + tap + 1;
        let before = outputs[tap];

        if model.extent(newest, frames).is_some() {
            assert_eq!(binding::read(&block, newest, &mut outputs[tap][..frames]), Ok(()),);
        } else {
            assert_eq!(binding::read(&block, newest, &mut outputs[tap][..frames]), Err(Error::InvalidAge),);
        }

        for (actual, expected) in outputs[tap][..frames].iter().zip(&before[..frames]) {
            assert_eq!(actual.to_bits(), expected.to_bits());
        }
    }

    check_integer_state(&block, &singles, &model);

    advance_all(&mut block, &mut singles, &mut model, sequence.sample());

    check_integer_state(&block, &singles, &model);
}

#[test]
fn delayed_blocks_cover_feasible_and_rejected_boundary_cells() {
    for frames in [64_usize, 512, 4096] {
        let capacities = [frames / 2, frames - 1, frames, frames + 1, frames + 2, frames + 3, 2 * frames - 1, 2 * frames, 2 * frames + 1];

        for capacity in capacities {
            for prefix in [capacity, 2 * capacity - 1] {
                for delay in [0, 1, frames] {
                    for taps in [1, 3] {
                        check_large_cell(capacity, frames, prefix, delay, taps);
                    }
                }
            }
        }
    }
}

#[test]
fn delayed_extent_calculations_reject_unrepresentable_controls() {
    assert_eq!(delayed_newest(0, 64, 64), Some(1));
    assert_eq!(delayed_newest(1, 64, 65), Some(2));
    assert_eq!(delayed_newest(1, 64, 64), None);
    assert_eq!(delayed_newest(64, 64, 128), Some(65));
    assert_eq!(delayed_newest(64, 64, 127), None);

    assert_eq!(delayed_newest(usize::MAX, 1, 65), None);
    assert_eq!(delayed_newest(usize::MAX - 1, 3, 65), None);
    assert_eq!(delayed_newest(usize::MAX, 0, usize::MAX), None);

    let mut storage = [f32::from_bits(POISON); 65];
    let mut history = History::new(&mut storage).unwrap();

    let mut input = [0.0_f32; 65];

    for (index, slot) in input.iter_mut().enumerate() {
        *slot = f32::from_bits(0x3f00_0000 + index as u32);
    }

    binding::append(&mut history, &input);

    let mut destination = [f32::from_bits(POISON); 65];

    for age in [usize::MAX - 1, usize::MAX] {
        for count in [0, 1, 2, 64, 65] {
            let before = destination.map(f32::to_bits);

            assert_eq!(binding::read(&history, age, &mut destination[..count]), Err(Error::InvalidAge),);

            assert_eq!(destination.map(f32::to_bits), before);

            for valid in 1..=65 {
                assert_eq!(history.read(valid).unwrap().to_bits(), input[65 - valid].to_bits(),);
            }
        }
    }
}

#[test]
fn long_append_allows_shorter_tail_after_full_extent_rejection() {
    for &capacity in CAPACITIES {
        let mut block_storage = [f32::from_bits(POISON); SMALL_LIMIT];
        let mut single_storage = [f32::from_bits(0xff80_0001); SMALL_LIMIT];
        let mut model_storage = [0_u32; SMALL_LIMIT];

        let mut block = History::new(&mut block_storage[..capacity]).unwrap();
        let mut singles = History::new(&mut single_storage[..capacity]).unwrap();
        let mut model = Chronology::new(&mut model_storage[..capacity]);

        let count = 2 * capacity + 3;
        let mut input = [0.0_f32; SMALL_INPUT];

        let mut sequence = Sequence::new(0x71d3_20ca_859b_4ef6 ^ capacity as u64);

        fill_samples(&mut input[..count], &mut sequence);

        append_all(&mut block, &mut singles, &mut model, &input[..count]);

        check_small_read(&block, &singles, &model, 1, count);

        for tail in 1..=capacity {
            let mut destination = [f32::from_bits(POISON); SMALL_LIMIT];

            assert_eq!(binding::read(&block, 1, &mut destination[..tail]), Ok(()),);

            for index in 0..tail {
                assert_eq!(destination[index].to_bits(), input[count - tail + index].to_bits(),);
            }

            check_small_read(&block, &singles, &model, 1, tail);
        }

        check_full_state(&block, &singles, &model);
    }
}
