#![forbid(unsafe_code)]

#[path = "oracle/moving.rs"]
mod moving;

use moving::{Control, moving_four, moving_one};
use std::hint::black_box;
use std::time::{Duration, Instant};
use transit_audio_delay::{Error, History};

const BLOCKS: &[usize] = &[64, 512];

const CAPACITIES: &[usize] = &[2, 3, 8, 17, 64, 67, 257, 512, 521, 4096, 4099];

const TIMED_CAPACITIES: &[usize] = &[8, 17, 64, 67, 512, 521, 4096, 4099];

const TRIALS: usize = 8;
const TIMED_FRAMES: usize = 131_072;

const PHASE_BITS: &[u32] = &[
    0x0000_0001,
    0x007f_ffff,
    0x0080_0000,
    0x32ff_ffff,
    0x3300_0000,
    0x3300_0001,
    0x3380_0000,
    0x3d00_0000,
    0x3d80_0000,
    0x3e00_0000,
    0x3e80_0000,
    0x3eaa_aaab,
    0x3eff_ffff,
    0x3f00_0000,
    0x3f00_0001,
    0x3f2a_aaab,
    0x3f40_0000,
    0x3f60_0000,
    0x3f7f_fffd,
    0x3f7f_fffe,
    0x3f7f_ffff,
];

const OUTPUT_POISON: u32 = 0x7fc5_2041;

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
}

fn make_samples(count: usize, seed: u64) -> Vec<f32> {
    let mut sequence = Sequence::new(seed);
    let mut samples = Vec::with_capacity(count);

    for index in 0..count {
        let word = sequence.word();

        let bits = match index % 113 {
            0 => 0x0000_0000,
            1 => 0x8000_0000,
            2 => 0x0000_0001,
            3 => 0x8000_0001,
            4 => 0x0000_0003,
            5 => 0x8000_0003,
            6 => 0x007f_ffff,
            7 => 0x807f_ffff,
            8 => 0x0080_0000,
            9 => 0x8080_0000,
            10 => 0x3f80_0000,
            11 => 0xbf80_0000,
            12 => 0x3f80_0001,
            13 => 0xbf80_0001,
            14 => 0x3f7f_ffff,
            15 => 0xbf7f_ffff,
            _ => {
                let sign = word & 0x8000_0000;
                let exponent = 119 + ((word >> 23) % 13);
                let mantissa = word & 0x007f_ffff;

                sign | (exponent << 23) | mantissa
            }
        };

        samples.push(f32::from_bits(bits));
    }

    samples
}

fn make_control(sequence: &mut Sequence, capacity: usize, time: usize, tap: usize) -> Control {
    assert!(capacity >= 2);
    assert!(tap < 4);

    let available = capacity - 1;
    let position = time % capacity;

    let boundary_age = if position == 0 { capacity - 1 } else { position };

    let age = match (time + tap * 3) % 12 {
        0 => 1,
        1 => capacity - 1,
        2 => boundary_age,
        3 => 1 + ((time + tap) % available),
        4 => 1 + ((time / 2 + tap) % available),
        5 => 1 + ((time + tap * 7) % available),
        6 => 1 + ((time / 3 + tap * 11) % available),
        7 => (capacity / 2).max(1).min(available),
        _ => 1 + sequence.index(available),
    };

    let phase_bits = match (time + tap * 5) % 8 {
        0 => PHASE_BITS[(time / 8 + tap) % PHASE_BITS.len()],
        1 => 0x3e80_0000 + sequence.word() % 0x0080_0000,
        2 => 0x3f00_0000 + sequence.word() % 0x0080_0000,
        3 => 0x3eff_fff8 + sequence.word() % 17,
        4 => 0x3f7f_fff0 + sequence.word() % 16,
        5 => PHASE_BITS[sequence.index(PHASE_BITS.len())],
        6 => 0x3d80_0000 + sequence.word() % 0x0180_0000,
        _ => 1 + sequence.word() % 0x3f7f_ffff,
    };

    let phase = f32::from_bits(phase_bits);

    assert!((1..capacity).contains(&age));
    assert!(phase > 0.0 && phase < 1.0);

    Control { age, phase }
}

struct Workload {
    capacity: usize,
    prefix: usize,
    stream: Vec<f32>,
    one: Vec<Control>,
    four: Vec<[Control; 4]>,
}

impl Workload {
    fn new(capacity: usize, prefix: usize, count: usize, seed: u64) -> Self {
        assert!(capacity >= 2);
        assert!(count != 0);

        let stream = make_samples(prefix.checked_add(count).unwrap(), seed ^ 0xa38e_bf74_6210_d59c);

        let mut sequence = Sequence::new(seed);
        let mut one = Vec::with_capacity(count);
        let mut four = Vec::with_capacity(count);

        for index in 0..count {
            let time = prefix + index;

            let taps = [
                make_control(&mut sequence, capacity, time, 0),
                make_control(&mut sequence, capacity, time, 1),
                make_control(&mut sequence, capacity, time, 2),
                make_control(&mut sequence, capacity, time, 3),
            ];

            one.push(taps[0]);
            four.push(taps);
        }

        Self { capacity, prefix, stream, one, four }
    }

    fn input(&self) -> &[f32] {
        &self.stream[self.prefix..]
    }

    fn initial_samples(&self) -> &[f32] {
        &self.stream[..self.prefix]
    }

    fn count(&self) -> usize {
        self.one.len()
    }
}

fn chronological_sample(stream: &[f32], time: usize, age: usize) -> f32 {
    assert!(age >= 1);
    assert!(time <= stream.len());

    if age > time { f32::from_bits(0) } else { stream[time - age] }
}

fn chronological_tap(stream: &[f32], time: usize, capacity: usize, control: Control) -> f32 {
    assert!((1..capacity).contains(&control.age));
    assert!(control.phase > 0.0 && control.phase < 1.0);

    let newer = chronological_sample(stream, time, control.age);
    let older = chronological_sample(stream, time, control.age + 1);

    let complement: f32 = 1.0_f32 - control.phase;
    let first: f32 = complement * newer;
    let second: f32 = control.phase * older;

    first + second
}

struct Expected {
    one: Vec<u32>,
    four: Vec<[u32; 4]>,
}

impl Expected {
    fn new(workload: &Workload) -> Self {
        let mut one = Vec::with_capacity(workload.count());
        let mut four = Vec::with_capacity(workload.count());

        for index in 0..workload.count() {
            let time = workload.prefix + index;

            let single = chronological_tap(&workload.stream, time, workload.capacity, workload.one[index]);

            let mut taps = [0_u32; 4];

            for (tap, destination) in taps.iter_mut().enumerate() {
                let expected = chronological_tap(&workload.stream, time, workload.capacity, workload.four[index][tap]);

                assert!(expected.is_finite());
                *destination = expected.to_bits();
            }

            assert!(single.is_finite());
            assert_eq!(single.to_bits(), taps[0]);

            one.push(single.to_bits());
            four.push(taps);
        }

        Self { one, four }
    }
}

fn check_state(history: &History<'_>, stream: &[f32], time: usize, capacity: usize) {
    assert_eq!(history.capacity(), capacity);
    assert!(time <= stream.len());

    for age in 1..=capacity {
        let expected = chronological_sample(stream, time, age).to_bits();

        assert_eq!(history.read(age).unwrap().to_bits(), expected, "integer capacity={capacity} time={time} age={age}",);

        for phase in [0.0_f32, -0.0_f32] {
            assert_eq!(history.read_linear(age, phase).unwrap().to_bits(), expected, "zero fraction capacity={capacity} time={time} age={age}",);
        }
    }

    assert_eq!(history.read(0), Err(Error::InvalidAge));

    assert_eq!(history.read(capacity.checked_add(1).unwrap()), Err(Error::InvalidAge),);

    assert_eq!(history.read_linear(capacity, 0.5), Err(Error::InvalidAge),);

    assert_eq!(history.read_linear(capacity, f32::NAN), Err(Error::InvalidFraction),);

    assert_eq!(history.read_linear(usize::MAX, f32::NAN), Err(Error::InvalidAge),);

    assert_eq!(history.capacity(), capacity);
}

fn prepare_history(history: &mut History<'_>, workload: &Workload) {
    assert_eq!(history.capacity(), workload.capacity);

    history.advance(f32::from_bits(0x7fc1_2345));
    history.advance(f32::from_bits(0xff80_0001));
    history.advance(f32::from_bits(0x8000_0000));

    history.reset();

    check_state(history, &workload.stream, 0, workload.capacity);

    for &sample in workload.initial_samples() {
        history.advance(sample);
    }

    check_state(history, &workload.stream, workload.prefix, workload.capacity);
}

fn check_one(actual: &[f32], expected: &[u32], controls: &[Control], offset: usize, capacity: usize) {
    assert_eq!(actual.len(), expected.len());
    assert_eq!(actual.len(), controls.len());

    for index in 0..actual.len() {
        let control = controls[index];

        assert_eq!(
            actual[index].to_bits(),
            expected[index],
            "one capacity={capacity} frame={} age={} phase={:08x}",
            offset + index,
            control.age,
            control.phase.to_bits(),
        );
    }
}

fn check_four(actual: &[[f32; 4]], expected: &[[u32; 4]], controls: &[[Control; 4]], offset: usize, capacity: usize) {
    assert_eq!(actual.len(), expected.len());
    assert_eq!(actual.len(), controls.len());

    for index in 0..actual.len() {
        for tap in 0..4 {
            let control = controls[index][tap];

            assert_eq!(
                actual[index][tap].to_bits(),
                expected[index][tap],
                "four capacity={capacity} frame={} tap={tap} age={} phase={:08x}",
                offset + index,
                control.age,
                control.phase.to_bits(),
            );
        }
    }
}

fn verify_workload(workload: &Workload, block: usize) {
    assert_ne!(block, 0);

    let expected = Expected::new(workload);
    let capacity = workload.capacity;
    let count = workload.count();
    let input = workload.input();

    let mut one_storage = vec![f32::from_bits(0x7fc1_2345); capacity];
    let mut four_storage = vec![f32::from_bits(0xff80_0001); capacity];

    let mut one_history = History::new(&mut one_storage).unwrap();
    let mut four_history = History::new(&mut four_storage).unwrap();

    prepare_history(&mut one_history, workload);
    prepare_history(&mut four_history, workload);

    let poison = f32::from_bits(OUTPUT_POISON);
    let mut one_output = vec![poison; count];
    let mut four_output = vec![[poison; 4]; count];

    let mut start = 0;

    while start < count {
        let end = (start + block).min(count);

        moving_one(&mut one_history, &input[start..end], &workload.one[start..end], &mut one_output[start..end]).unwrap();

        moving_four(&mut four_history, &input[start..end], &workload.four[start..end], &mut four_output[start..end]).unwrap();

        check_one(&one_output[start..end], &expected.one[start..end], &workload.one[start..end], start, capacity);

        check_four(&four_output[start..end], &expected.four[start..end], &workload.four[start..end], start, capacity);

        for index in start..end {
            assert_eq!(one_output[index].to_bits(), four_output[index][0].to_bits(), "shared first tap capacity={capacity} frame={index}",);
        }

        let time = workload.prefix + end;

        check_state(&one_history, &workload.stream, time, capacity);
        check_state(&four_history, &workload.stream, time, capacity);

        start = end;
    }

    check_one(&one_output, &expected.one, &workload.one, 0, capacity);

    check_four(&four_output, &expected.four, &workload.four, 0, capacity);

    check_state(&one_history, &workload.stream, workload.stream.len(), capacity);

    check_state(&four_history, &workload.stream, workload.stream.len(), capacity);
}

fn timed_one(history: &mut History<'_>, input: &[f32], controls: &[Control], output: &mut [f32], block: usize) -> Duration {
    assert_ne!(block, 0);
    assert_eq!(input.len(), controls.len());
    assert_eq!(input.len(), output.len());
    assert_eq!(input.len() % block, 0);

    let start = Instant::now();

    for ((samples, phases), destinations) in input.chunks_exact(block).zip(controls.chunks_exact(block)).zip(output.chunks_exact_mut(block)) {
        moving_one(black_box(&mut *history), black_box(samples), black_box(phases), black_box(destinations)).unwrap();
    }

    let elapsed = start.elapsed();

    black_box(&*output);
    black_box(&*history);

    elapsed
}

fn timed_four(history: &mut History<'_>, input: &[f32], controls: &[[Control; 4]], output: &mut [[f32; 4]], block: usize) -> Duration {
    assert_ne!(block, 0);
    assert_eq!(input.len(), controls.len());
    assert_eq!(input.len(), output.len());
    assert_eq!(input.len() % block, 0);

    let start = Instant::now();

    for ((samples, phases), destinations) in input.chunks_exact(block).zip(controls.chunks_exact(block)).zip(output.chunks_exact_mut(block)) {
        moving_four(black_box(&mut *history), black_box(samples), black_box(phases), black_box(destinations)).unwrap();
    }

    let elapsed = start.elapsed();

    black_box(&*output);
    black_box(&*history);

    elapsed
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Summary {
    minimum: f64,
    lower_quartile: f64,
    median: f64,
    upper_quartile: f64,
}

fn median_of_sorted(values: &[f64]) -> f64 {
    assert!(!values.is_empty());

    let middle = values.len() / 2;

    if values.len().is_multiple_of(2) { (values[middle - 1] + values[middle]) * 0.5 } else { values[middle] }
}

fn summarize(values: &[f64]) -> Summary {
    assert!(values.len() >= 2);
    assert!(values.iter().all(|value| value.is_finite() && *value >= 0.0));

    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);

    let middle = sorted.len() / 2;
    let upper_start = middle + sorted.len() % 2;

    Summary {
        minimum: sorted[0],
        lower_quartile: median_of_sorted(&sorted[..middle]),
        median: median_of_sorted(&sorted),
        upper_quartile: median_of_sorted(&sorted[upper_start..]),
    }
}

fn summary_fields(summary: Summary) -> String {
    format!("{:.6},{:.6},{:.6},{:.6}", summary.minimum, summary.lower_quartile, summary.median, summary.upper_quartile,)
}

fn report(capacity: usize, block: usize, prefix: usize, count: usize, taps: usize, durations: &[Duration]) {
    assert_eq!(durations.len(), TRIALS);
    assert!(taps == 1 || taps == 4);
    assert_ne!(count, 0);

    let total_taps = count.checked_mul(taps).unwrap();

    let per_frame: Vec<f64> = durations.iter().map(|elapsed| elapsed.as_secs_f64() * 1e9 / count as f64).collect();

    let per_tap: Vec<f64> = durations.iter().map(|elapsed| elapsed.as_secs_f64() * 1e9 / total_taps as f64).collect();

    let frame_fields = summary_fields(summarize(&per_frame));
    let tap_fields = summary_fields(summarize(&per_tap));

    println!("{capacity},{block},{prefix},{count},{taps},{total_taps},{TRIALS},{frame_fields},{tap_fields}",);
}

fn measure_case(capacity: usize, block: usize) {
    assert_eq!(TIMED_FRAMES % block, 0);

    let prefix = capacity * 2 - 1;

    let seed = 0x529a_0c73_8bd1_f46e ^ capacity as u64;

    let workload = Workload::new(capacity, prefix, TIMED_FRAMES, seed);
    let expected = Expected::new(&workload);

    let input = workload.input();
    let count = workload.count();

    let mut one_times = Vec::with_capacity(TRIALS);
    let mut four_times = Vec::with_capacity(TRIALS);

    let poison = f32::from_bits(OUTPUT_POISON);
    let mut one_output = vec![poison; count];
    let mut four_output = vec![[poison; 4]; count];

    for trial in 0..=TRIALS {
        let mut one_storage = vec![f32::from_bits(0x7fc1_2345); capacity];
        let mut four_storage = vec![f32::from_bits(0xff80_0001); capacity];

        let mut one_history = History::new(&mut one_storage).unwrap();
        let mut four_history = History::new(&mut four_storage).unwrap();

        prepare_history(&mut one_history, &workload);
        prepare_history(&mut four_history, &workload);

        one_output.fill(poison);
        four_output.fill([poison; 4]);

        let (one_elapsed, four_elapsed) = if trial % 2 == 0 {
            let first = timed_one(&mut one_history, input, &workload.one, &mut one_output, block);

            let second = timed_four(&mut four_history, input, &workload.four, &mut four_output, block);

            (first, second)
        } else {
            let first = timed_four(&mut four_history, input, &workload.four, &mut four_output, block);

            let second = timed_one(&mut one_history, input, &workload.one, &mut one_output, block);

            (second, first)
        };

        check_one(&one_output, &expected.one, &workload.one, 0, capacity);

        check_four(&four_output, &expected.four, &workload.four, 0, capacity);

        for index in 0..count {
            assert_eq!(
                one_output[index].to_bits(),
                four_output[index][0].to_bits(),
                "shared first tap capacity={capacity} block={block} frame={index}",
            );
        }

        check_state(&one_history, &workload.stream, workload.stream.len(), capacity);

        check_state(&four_history, &workload.stream, workload.stream.len(), capacity);

        if trial != 0 {
            one_times.push(one_elapsed);
            four_times.push(four_elapsed);
        }
    }

    report(capacity, block, prefix, count, 1, &one_times);
    report(capacity, block, prefix, count, 4, &four_times);
}

#[test]
fn moving_controls_are_valid_and_vary_independently() {
    for &capacity in CAPACITIES {
        let workload = Workload::new(capacity, capacity - 1, 4 * capacity + 1024, 0xb51a_63f9_207c_84de ^ capacity as u64);

        let mut saw_newest = false;
        let mut saw_oldest_pair = false;
        let mut saw_phase_change = false;
        let mut saw_age_change = false;
        let mut saw_multiple_phases = false;

        for index in 0..workload.count() {
            let single = workload.one[index];
            let taps = workload.four[index];

            assert_eq!(single.age, taps[0].age);
            assert_eq!(single.phase.to_bits(), taps[0].phase.to_bits());

            for control in taps {
                assert!((1..capacity).contains(&control.age));
                assert!(control.phase > 0.0 && control.phase < 1.0);

                saw_newest |= control.age == 1;
                saw_oldest_pair |= control.age == capacity - 1;
            }

            saw_multiple_phases |= taps[1].phase.to_bits() != taps[0].phase.to_bits();

            if index != 0 {
                let previous = workload.one[index - 1];

                saw_age_change |= previous.age != single.age;
                saw_phase_change |= previous.phase.to_bits() != single.phase.to_bits();
            }
        }

        assert!(saw_newest);
        assert!(saw_oldest_pair);
        assert!(saw_phase_change);
        assert!(saw_multiple_phases);

        if capacity > 2 {
            assert!(saw_age_change);
        }
    }
}

#[test]
fn moving_taps_match_chronological_reference_across_blocks_and_wrap() {
    for &block in BLOCKS {
        for &capacity in CAPACITIES {
            let count = 2 * capacity + 3 * block + 7;

            for prefix in [0, capacity - 1, capacity, 2 * capacity - 1] {
                let seed = 0x741f_a9d2_035b_8ec6 ^ capacity as u64 ^ ((block as u64) << 32) ^ prefix as u64;

                let workload = Workload::new(capacity, prefix, count, seed);

                verify_workload(&workload, block);
            }
        }
    }
}

#[test]
fn moving_taps_cover_every_adjacent_logical_pair() {
    for &capacity in &[2_usize, 3, 5, 8, 17, 64, 67, 257] {
        for &block in BLOCKS {
            let prefix = 2 * capacity - 1;
            let count = 4 * capacity + block + 3;

            let mut workload = Workload::new(capacity, prefix, count, 0x46b2_a170_8f35_cd9e ^ capacity as u64);

            let available = capacity - 1;
            let mut visited = vec![false; available];

            for index in 0..count {
                let age = 1 + index % available;
                let phase = f32::from_bits(PHASE_BITS[index % PHASE_BITS.len()]);

                workload.one[index] = Control { age, phase };
                workload.four[index][0] = workload.one[index];

                workload.four[index][1] = Control { age: 1, phase: f32::from_bits(0x3eff_ffff) };

                workload.four[index][2] = Control { age: available, phase: f32::from_bits(0x3f00_0001) };

                workload.four[index][3] =
                    Control { age: available - index % available, phase: f32::from_bits(PHASE_BITS[(index + 7) % PHASE_BITS.len()]) };

                visited[age - 1] = true;
            }

            assert!(visited.iter().all(|&present| present));

            verify_workload(&workload, block);
        }
    }
}

#[test]
fn moving_taps_exercise_adjacent_samples_across_repeated_wrap() {
    for &capacity in &[2_usize, 3, 8, 17, 64, 67, 512, 521] {
        for &block in BLOCKS {
            let prefix = capacity;
            let count = 3 * capacity + block + 5;

            let mut workload = Workload::new(capacity, prefix, count, 0xe36a_8b17_5024_c9fd ^ capacity as u64);

            let mut crossings = 0;

            for index in 0..count {
                let time = prefix + index;
                let position = time % capacity;

                let age = if position == 0 {
                    capacity - 1
                } else {
                    crossings += 1;
                    position
                };

                let phase = f32::from_bits(PHASE_BITS[(index * 5 + 3) % PHASE_BITS.len()]);

                workload.one[index] = Control { age, phase };
                workload.four[index][0] = workload.one[index];

                workload.four[index][1] = Control { age, phase: f32::from_bits(0x3f00_0000) };

                workload.four[index][2] = Control { age, phase: f32::from_bits(0x0000_0001) };

                workload.four[index][3] = Control { age, phase: f32::from_bits(0x3f7f_ffff) };
            }

            assert!(crossings >= 2 * (capacity - 1));

            verify_workload(&workload, block);
        }
    }
}

#[test]
fn moving_wrappers_accept_empty_blocks_without_advancing() {
    let capacity = 17;
    let mut storage = vec![f32::from_bits(0xff80_0001); capacity];

    let mut history = History::new(&mut storage).unwrap();

    let stream = make_samples(3 * capacity + 1, 0x6fb5_d382_7ac1_904e);

    for &sample in &stream {
        history.advance(sample);
    }

    check_state(&history, &stream, stream.len(), capacity);

    moving_one(&mut history, &[], &[], &mut []).unwrap();

    check_state(&history, &stream, stream.len(), capacity);

    moving_four(&mut history, &[], &[], &mut []).unwrap();

    check_state(&history, &stream, stream.len(), capacity);
}

#[test]
fn moving_summary_uses_medians_of_sorted_halves() {
    let values = [8.0, 3.0, 6.0, 1.0, 7.0, 4.0, 2.0, 5.0];

    assert_eq!(summarize(&values), Summary { minimum: 1.0, lower_quartile: 2.5, median: 4.5, upper_quartile: 6.5 },);

    let identical = [11.0; 8];

    assert_eq!(summarize(&identical), Summary { minimum: 11.0, lower_quartile: 11.0, median: 11.0, upper_quartile: 11.0 },);
}

#[test]
#[ignore = "Moving fractional tap timing intended for isolated optimized execution"]
fn benchmark_moving_fractional_taps() {
    println!(concat!(
        "capacity,block_frames,prefix,frames,taps_per_frame,total_taps,trials,",
        "ns_per_frame_min,ns_per_frame_q1,ns_per_frame_median,ns_per_frame_q3,",
        "ns_per_tap_min,ns_per_tap_q1,ns_per_tap_median,ns_per_tap_q3",
    ));

    for &block in BLOCKS {
        for &capacity in TIMED_CAPACITIES {
            measure_case(capacity, block);
        }
    }
}
