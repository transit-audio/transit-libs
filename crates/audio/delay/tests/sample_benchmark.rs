#[path = "oracle/provisional_adapter.rs"]
mod provisional_adapter;

use provisional_adapter::{Error, Subject};
use std::hint::black_box;
use std::time::{Duration, Instant};

const FRAMES: &[usize] = &[64, 512, 4096];

const CAPACITIES: &[usize] = &[1, 3, 8, 17, 64, 67, 512, 521, 4096, 4099, 16384, 16411, 65536, 65537];

const TRIALS: usize = 8;
const TARGET_SAMPLES: usize = 262_144;

struct TwoCopy {
    history: Vec<f32>,
    oldest: usize,
}

impl TwoCopy {
    fn new(capacity: usize) -> Self {
        assert!(capacity != 0);
        Self { history: vec![0.0; capacity], oldest: 0 }
    }

    fn reset(&mut self) {
        self.history.fill(0.0);
        self.oldest = 0;
    }

    fn process(&mut self, input: &[f32], output: &mut [f32]) {
        assert_eq!(input.len(), output.len());

        let capacity = self.history.len();
        let mut consumed = 0;

        while consumed < input.len() {
            let count = (capacity - self.oldest).min(input.len() - consumed);
            let end = self.oldest + count;
            let next = consumed + count;

            output[consumed..next].copy_from_slice(&self.history[self.oldest..end]);
            self.history[self.oldest..end].copy_from_slice(&input[consumed..next]);

            self.oldest = if end == capacity { 0 } else { end };
            consumed = next;
        }
    }

    fn integer_bits(&self, age: usize) -> u32 {
        let capacity = self.history.len();
        assert!((1..=capacity).contains(&age));

        let index = if age <= self.oldest { self.oldest - age } else { capacity - (age - self.oldest) };

        self.history[index].to_bits()
    }
}

fn sample_loop(subject: &mut Subject<'_>, age: usize, input: &[f32], output: &mut [f32]) {
    assert_eq!(input.len(), output.len());

    for (slot, &sample) in output.iter_mut().zip(input) {
        *slot = subject.integer(age).unwrap();
        subject.advance(sample);
    }
}

fn inputs(count: usize, seed: u64) -> Vec<f32> {
    let mut state = seed;
    let mut values = Vec::with_capacity(count);

    for index in 0..count {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;

        let word = (state ^ (state >> 32)) as u32;
        let bits = match index % 257 {
            0 => 0x8000_0000,
            1 => 0x0000_0001,
            2 => 0x807f_ffff,
            3 => 0x7fc1_2345,
            4 => 0xff80_0001,
            5 => 0x7f80_0000,
            6 => 0xff80_0000,
            _ => (word & 0x807f_ffff) | 0x3f00_0000,
        };

        values.push(f32::from_bits(bits));
    }

    values
}

fn check_outputs(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());

    for (index, (&got, &want)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(got.to_bits(), want.to_bits(), "output index={index} actual={:08x} expected={:08x}", got.to_bits(), want.to_bits(),);
    }
}

fn check_history(subject: &Subject<'_>, reference: &TwoCopy) {
    let capacity = reference.history.len();

    assert_eq!(subject.capacity(), capacity);

    for age in 1..=capacity {
        let actual = subject.integer(age).unwrap().to_bits();
        let expected = reference.integer_bits(age);

        assert_eq!(actual, expected, "capacity={capacity} age={age} actual={actual:08x} expected={expected:08x}",);
    }

    let beyond = capacity.checked_add(1).unwrap();

    assert_eq!(subject.integer(beyond), Err(Error::InvalidAge));
    assert_eq!(subject.linear(beyond, 0.0), Err(Error::InvalidAge));
    assert_eq!(subject.linear(beyond, -0.0), Err(Error::InvalidAge));
    assert_eq!(subject.linear(beyond, f32::NAN), Err(Error::InvalidAge));

    assert_eq!(subject.linear(capacity, f32::NAN), Err(Error::InvalidFraction),);

    assert_eq!(subject.linear(capacity, 0.5), Err(Error::InvalidAge),);

    for fraction in [0.0_f32, -0.0_f32] {
        assert_eq!(subject.linear(capacity, fraction).unwrap().to_bits(), reference.integer_bits(capacity),);
    }

    assert_eq!(subject.capacity(), capacity);
}

fn check_against_stream(subject: &Subject<'_>, reference: &TwoCopy, stream: &[f32]) {
    let capacity = reference.history.len();

    for age in 1..=capacity {
        let expected = if age <= stream.len() { stream[stream.len() - age].to_bits() } else { 0 };

        assert_eq!(subject.integer(age).unwrap().to_bits(), expected, "subject capacity={capacity} age={age}",);

        assert_eq!(reference.integer_bits(age), expected, "reference capacity={capacity} age={age}",);
    }

    assert_eq!(subject.integer(capacity.checked_add(1).unwrap()), Err(Error::InvalidAge),);
}

fn check_stream_outputs(output: &[f32], stream: &[f32], start: usize, capacity: usize) {
    assert!(start <= stream.len());
    assert!(output.len() <= stream.len() - start);

    for (offset, value) in output.iter().enumerate() {
        let time = start + offset;
        let expected = if time >= capacity { stream[time - capacity].to_bits() } else { 0 };

        assert_eq!(value.to_bits(), expected, "capacity={capacity} time={time}",);
    }
}

fn check_reset_silence(subject: &Subject<'_>, reference: &TwoCopy) {
    let capacity = reference.history.len();

    check_history(subject, reference);
    check_against_stream(subject, reference, &[]);

    for age in 1..=capacity {
        assert_eq!(subject.integer(age).unwrap().to_bits(), 0, "reset capacity={capacity} age={age}",);

        assert_eq!(subject.linear(age, 0.0).unwrap().to_bits(), 0, "reset positive zero fraction capacity={capacity} age={age}",);

        assert_eq!(subject.linear(age, -0.0).unwrap().to_bits(), 0, "reset negative zero fraction capacity={capacity} age={age}",);
    }
}

fn prepare_reset(
    subject: &mut Subject<'_>,
    reference: &mut TwoCopy,
    capacity: usize,
    contamination: &[f32],
    subject_output: &mut [f32],
    reference_output: &mut [f32],
) {
    assert_eq!(reference.history.len(), capacity);
    assert!(contamination.len() > capacity);
    assert_eq!(subject_output.len(), contamination.len());
    assert_eq!(reference_output.len(), contamination.len());

    sample_loop(subject, capacity, contamination, subject_output);
    reference.process(contamination, reference_output);

    check_outputs(subject_output, reference_output);
    check_stream_outputs(subject_output, contamination, 0, capacity);
    check_history(subject, reference);
    check_against_stream(subject, reference, contamination);

    subject.reset();
    reference.reset();

    check_reset_silence(subject, reference);
}

fn verify_case(capacity: usize, frames: usize, prefix: usize) {
    let count = prefix + 3 * frames + capacity + 5;
    let stream = inputs(count, 0x17a9_38b2_61cd_f405 ^ capacity as u64 ^ ((frames as u64) << 32));

    let mut storage = vec![f32::from_bits(0xffc5_4321); capacity];
    let mut subject = Subject::new(&mut storage).unwrap();
    let mut reference = TwoCopy::new(capacity);

    check_history(&subject, &reference);
    check_against_stream(&subject, &reference, &[]);

    let mut actual = vec![0.0; frames.max(prefix)];
    let mut expected = vec![0.0; frames.max(prefix)];

    if prefix != 0 {
        let input = &stream[..prefix];

        sample_loop(&mut subject, capacity, input, &mut actual[..prefix]);
        reference.process(input, &mut expected[..prefix]);

        check_outputs(&actual[..prefix], &expected[..prefix]);
        check_stream_outputs(&actual[..prefix], &stream, 0, capacity);
        check_history(&subject, &reference);
        check_against_stream(&subject, &reference, &stream[..prefix]);
    }

    let mut start = prefix;
    let mut block = 0;

    while start < count {
        let end = (start + frames).min(count);
        let length = end - start;
        let input = &stream[start..end];

        sample_loop(&mut subject, capacity, input, &mut actual[..length]);
        reference.process(input, &mut expected[..length]);

        check_outputs(&actual[..length], &expected[..length]);
        check_stream_outputs(&actual[..length], &stream, start, capacity);

        if block < 3 || end == count || start / capacity != end / capacity {
            check_history(&subject, &reference);
            check_against_stream(&subject, &reference, &stream[..end]);
        }

        start = end;
        block += 1;
    }

    check_history(&subject, &reference);
    check_against_stream(&subject, &reference, &stream);
}

fn verify_reset_case(capacity: usize, frames: usize) {
    let seed = 0x63db_91a2_47fe_b805 ^ capacity as u64 ^ ((frames as u64) << 32);

    let contamination_count = capacity + capacity / 2 + 1;
    let contamination = inputs(contamination_count, seed);
    let mut contaminated_actual = vec![0.0; contamination_count];
    let mut contaminated_expected = vec![0.0; contamination_count];

    let mut storage = vec![f32::from_bits(0xffc5_4321); capacity];
    let mut subject = Subject::new(&mut storage).unwrap();
    let mut reference = TwoCopy::new(capacity);

    let prefix = capacity.saturating_sub(1);
    let count = prefix + 3 * frames + capacity + 5;
    let stream = inputs(count, seed ^ 0xd419_30af_8e76_2bc1);

    let mut actual = vec![f32::from_bits(0x7fc0_1001); count];
    let mut expected = vec![f32::from_bits(0xffc0_2002); count];

    prepare_reset(&mut subject, &mut reference, capacity, &contamination, &mut contaminated_actual, &mut contaminated_expected);

    sample_loop(&mut subject, capacity, &stream[..prefix], &mut actual[..prefix]);

    reference.process(&stream[..prefix], &mut expected[..prefix]);

    check_outputs(&actual[..prefix], &expected[..prefix]);
    check_stream_outputs(&actual[..prefix], &stream, 0, capacity);
    check_history(&subject, &reference);
    check_against_stream(&subject, &reference, &stream[..prefix]);

    let mut start = prefix;

    while start < count {
        let end = (start + frames).min(count);

        sample_loop(&mut subject, capacity, &stream[start..end], &mut actual[start..end]);

        reference.process(&stream[start..end], &mut expected[start..end]);

        check_outputs(&actual[start..end], &expected[start..end]);
        check_stream_outputs(&actual[start..end], &stream, start, capacity);

        if start == prefix || end == count || start / capacity != end / capacity {
            check_history(&subject, &reference);
            check_against_stream(&subject, &reference, &stream[..end]);
        }

        start = end;
    }

    check_outputs(&actual, &expected);
    check_stream_outputs(&actual, &stream, 0, capacity);
    check_history(&subject, &reference);
    check_against_stream(&subject, &reference, &stream);

    subject.reset();
    reference.reset();

    check_reset_silence(&subject, &reference);

    let partial = (capacity / 2).max(1).min(frames);
    let tail = &stream[count - partial..];

    sample_loop(&mut subject, capacity, tail, &mut actual[..partial]);

    reference.process(tail, &mut expected[..partial]);

    check_outputs(&actual[..partial], &expected[..partial]);
    check_stream_outputs(&actual[..partial], tail, 0, capacity);
    check_history(&subject, &reference);
    check_against_stream(&subject, &reference, tail);
}

fn timed_subject(subject: &mut Subject<'_>, age: usize, input: &[f32], output: &mut [f32], frames: usize) -> Duration {
    assert_eq!(input.len(), output.len());
    assert!(frames != 0);
    assert_eq!(input.len() % frames, 0);

    let start = Instant::now();

    for (source, destination) in input.chunks_exact(frames).zip(output.chunks_exact_mut(frames)) {
        sample_loop(black_box(&mut *subject), age, black_box(source), black_box(destination));
    }

    let elapsed = start.elapsed();
    black_box(&*output);
    black_box(&*subject);
    elapsed
}

fn timed_reference(reference: &mut TwoCopy, input: &[f32], output: &mut [f32], frames: usize) -> Duration {
    assert_eq!(input.len(), output.len());
    assert!(frames != 0);
    assert_eq!(input.len() % frames, 0);

    let start = Instant::now();

    for (source, destination) in input.chunks_exact(frames).zip(output.chunks_exact_mut(frames)) {
        black_box(&mut *reference).process(black_box(source), black_box(destination));
    }

    let elapsed = start.elapsed();
    black_box(&*output);
    black_box(&*reference);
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

fn nanoseconds_per_frame(elapsed: Duration, count: usize) -> f64 {
    assert!(count != 0);
    elapsed.as_secs_f64() * 1e9 / count as f64
}

fn paired_ratio_summary(subject_times: &[Duration], reference_times: &[Duration]) -> Option<Summary> {
    assert_eq!(subject_times.len(), reference_times.len());
    assert!(subject_times.len() >= 2);

    let mut ratios = Vec::with_capacity(subject_times.len());

    for (&subject, &reference) in subject_times.iter().zip(reference_times) {
        if reference.is_zero() {
            return None;
        }

        ratios.push(subject.as_secs_f64() / reference.as_secs_f64());
    }

    Some(summarize(&ratios))
}

fn summary_fields(summary: Summary) -> String {
    format!("{:.6},{:.6},{:.6},{:.6}", summary.minimum, summary.lower_quartile, summary.median, summary.upper_quartile,)
}

fn report_case(capacity: usize, frames: usize) {
    let prefix = capacity.saturating_sub(1);
    let blocks = TARGET_SAMPLES.div_ceil(frames);
    let count = blocks * frames;

    assert_eq!(count % frames, 0);

    let seed = 0x82be_56c7_143a_d90f ^ capacity as u64 ^ ((frames as u64) << 32);

    let stream = inputs(prefix + count, seed);
    let (warmup, input) = stream.split_at(prefix);

    let contamination_count = capacity + capacity / 2 + 1;
    let contamination = inputs(contamination_count, seed ^ 0x9a62_147d_506b_83ef);

    let mut subject_times = Vec::with_capacity(TRIALS);
    let mut reference_times = Vec::with_capacity(TRIALS);

    let mut actual = vec![0.0; count];
    let mut expected = vec![0.0; count];
    let mut initial_actual = vec![0.0; prefix];
    let mut initial_expected = vec![0.0; prefix];

    let mut contaminated_actual = vec![0.0; contamination_count];
    let mut contaminated_expected = vec![0.0; contamination_count];

    for trial in 0..=TRIALS {
        let mut storage = vec![f32::from_bits(0x7fc1_2345); capacity];
        let mut subject = Subject::new(&mut storage).unwrap();
        let mut reference = TwoCopy::new(capacity);

        prepare_reset(&mut subject, &mut reference, capacity, &contamination, &mut contaminated_actual, &mut contaminated_expected);

        sample_loop(&mut subject, capacity, warmup, &mut initial_actual);
        reference.process(warmup, &mut initial_expected);

        check_outputs(&initial_actual, &initial_expected);
        check_stream_outputs(&initial_actual, &stream, 0, capacity);
        check_history(&subject, &reference);
        check_against_stream(&subject, &reference, warmup);

        actual.fill(f32::from_bits(0x7fc0_1001));
        expected.fill(f32::from_bits(0xffc0_2002));

        let (subject_elapsed, reference_elapsed) = if trial % 2 == 0 {
            let first = timed_subject(&mut subject, capacity, input, &mut actual, frames);

            let second = timed_reference(&mut reference, input, &mut expected, frames);

            (first, second)
        } else {
            let first = timed_reference(&mut reference, input, &mut expected, frames);

            let second = timed_subject(&mut subject, capacity, input, &mut actual, frames);

            (second, first)
        };

        check_outputs(&actual, &expected);
        check_stream_outputs(&actual, &stream, prefix, capacity);
        check_history(&subject, &reference);
        check_against_stream(&subject, &reference, &stream);

        if trial != 0 {
            subject_times.push(subject_elapsed);
            reference_times.push(reference_elapsed);
        }
    }

    assert_eq!(subject_times.len(), TRIALS);
    assert_eq!(reference_times.len(), TRIALS);

    let subject_ns: Vec<f64> = subject_times.iter().map(|&elapsed| nanoseconds_per_frame(elapsed, count)).collect();

    let reference_ns: Vec<f64> = reference_times.iter().map(|&elapsed| nanoseconds_per_frame(elapsed, count)).collect();

    let subject_fields = summary_fields(summarize(&subject_ns));
    let reference_fields = summary_fields(summarize(&reference_ns));

    let ratio_fields = match paired_ratio_summary(&subject_times, &reference_times) {
        Some(summary) => summary_fields(summary),
        None => String::from("unresolved,unresolved,unresolved,unresolved"),
    };

    println!("{capacity},{frames},{prefix},{count},{TRIALS},{subject_fields},{reference_fields},{ratio_fields}",);
}

#[test]
fn two_copy_and_sample_loop_have_identical_behavior() {
    for &frames in FRAMES {
        for &capacity in CAPACITIES {
            verify_case(capacity, frames, 0);
            verify_case(capacity, frames, capacity.saturating_sub(1));
            verify_case(capacity, frames, capacity + capacity / 2);
        }
    }
}

#[test]
fn benchmark_reset_preserves_output_and_final_history_semantics() {
    for &frames in FRAMES {
        for &capacity in CAPACITIES {
            verify_reset_case(capacity, frames);
        }
    }
}

#[test]
fn benchmark_summary_uses_medians_of_sorted_halves() {
    let observations = [8.0, 3.0, 6.0, 1.0, 7.0, 4.0, 2.0, 5.0];

    assert_eq!(summarize(&observations), Summary { minimum: 1.0, lower_quartile: 2.5, median: 4.5, upper_quartile: 6.5 },);

    let repeated = [3.0; 8];

    assert_eq!(summarize(&repeated), Summary { minimum: 3.0, lower_quartile: 3.0, median: 3.0, upper_quartile: 3.0 },);
}

#[test]
fn benchmark_ratio_summary_preserves_trial_pairing() {
    let subject = [1_u64, 4, 12, 32, 80, 192, 448, 1024].map(Duration::from_secs);

    let reference = [1_u64, 2, 4, 8, 16, 32, 64, 128].map(Duration::from_secs);

    assert_eq!(paired_ratio_summary(&subject, &reference), Some(Summary { minimum: 1.0, lower_quartile: 2.5, median: 4.5, upper_quartile: 6.5 }),);

    let mut unresolved = reference;
    unresolved[3] = Duration::ZERO;

    assert_eq!(paired_ratio_summary(&subject, &unresolved), None);
}

#[test]
#[ignore = "Timing experiment intended for isolated optimized execution"]
fn compare_sample_loop_with_two_copy_reference() {
    println!(concat!(
        "capacity,frames,prefix,samples,trials,",
        "sample_ns_min,sample_ns_q1,sample_ns_median,sample_ns_q3,",
        "two_copy_ns_min,two_copy_ns_q1,two_copy_ns_median,two_copy_ns_q3,",
        "paired_ratio_min,paired_ratio_q1,paired_ratio_median,paired_ratio_q3",
    ));

    for &frames in FRAMES {
        for &capacity in CAPACITIES {
            verify_case(capacity, frames, capacity.saturating_sub(1));
            verify_reset_case(capacity, frames);
            report_case(capacity, frames);
        }
    }
}
