#![forbid(unsafe_code)]

pub struct Chronology<'a> {
    samples: &'a mut [u32],
}

impl<'a> Chronology<'a> {
    pub fn new(samples: &'a mut [u32]) -> Self {
        assert!(!samples.is_empty());

        samples.fill(0);

        Self { samples }
    }

    pub fn capacity(&self) -> usize {
        self.samples.len()
    }

    pub fn reset(&mut self) {
        self.samples.fill(0);
    }

    pub fn advance(&mut self, sample: f32) {
        let last = self.samples.len() - 1;

        self.samples.copy_within(1.., 0);
        self.samples[last] = sample.to_bits();
    }

    pub fn append(&mut self, input: &[f32]) {
        let capacity = self.samples.len();

        if input.len() >= capacity {
            let retained = &input[input.len() - capacity..];

            for (slot, &sample) in self.samples.iter_mut().zip(retained) {
                *slot = sample.to_bits();
            }

            return;
        }

        let retained = capacity - input.len();

        self.samples.copy_within(input.len().., 0);

        for (slot, &sample) in self.samples[retained..].iter_mut().zip(input) {
            *slot = sample.to_bits();
        }
    }

    pub fn integer_bits(&self, age: usize) -> Option<u32> {
        if age == 0 || age > self.samples.len() {
            return None;
        }

        Some(self.samples[self.samples.len() - age])
    }

    pub fn linear(&self, age: usize, phase: f32) -> Option<f32> {
        let newer = f32::from_bits(self.integer_bits(age)?);

        if phase == 0.0 {
            return Some(newer);
        }

        if !(phase > 0.0 && phase < 1.0) || age == self.samples.len() {
            return None;
        }

        let older = f32::from_bits(self.integer_bits(age + 1)?);

        let complement: f32 = 1.0_f32 - phase;
        let first: f32 = complement * newer;
        let second: f32 = phase * older;

        Some(first + second)
    }

    pub fn extent(&self, newest: usize, count: usize) -> Option<core::ops::Range<usize>> {
        let capacity = self.samples.len();

        if newest == 0 || newest > capacity {
            return None;
        }

        let end = capacity - newest + 1;
        let start = end.checked_sub(count)?;

        Some(start..end)
    }

    pub fn read(&self, newest: usize, destination: &mut [u32]) -> bool {
        let Some(range) = self.extent(newest, destination.len()) else {
            return false;
        };

        destination.copy_from_slice(&self.samples[range]);

        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_chronological_examples() {
        let mut slots = [0xffff_ffff; 5];
        let mut model = Chronology::new(&mut slots);

        let mut initial = [1_u32; 5];

        assert!(model.read(1, &mut initial));
        assert_eq!(initial, [0; 5]);

        model.append(&[f32::from_bits(11), f32::from_bits(22), f32::from_bits(33)]);

        let mut all = [0_u32; 5];

        assert!(model.read(1, &mut all));
        assert_eq!(all, [0, 0, 11, 22, 33]);

        let mut delayed = [0_u32; 3];

        assert!(model.read(2, &mut delayed));
        assert_eq!(delayed, [0, 11, 22]);

        model.advance(f32::from_bits(44));
        model.advance(f32::from_bits(55));
        model.advance(f32::from_bits(66));

        assert!(model.read(1, &mut all));
        assert_eq!(all, [22, 33, 44, 55, 66]);

        model.append(&[f32::from_bits(77), f32::from_bits(88), f32::from_bits(99), f32::from_bits(111), f32::from_bits(122), f32::from_bits(133)]);

        assert!(model.read(1, &mut all));
        assert_eq!(all, [88, 99, 111, 122, 133]);

        let mut rejected = [0x7fc1_2345; 3];

        assert!(!model.read(4, &mut rejected));
        assert_eq!(rejected, [0x7fc1_2345; 3]);

        assert!(model.read(5, &mut []));
        assert!(!model.read(0, &mut []));
        assert!(!model.read(usize::MAX, &mut []));

        model.reset();

        assert!(model.read(1, &mut all));
        assert_eq!(all, [0; 5]);
    }

    #[test]
    fn chronological_append_agrees_with_individual_shifts() {
        let mut first_slots = [0_u32; 17];
        let mut second_slots = [0_u32; 17];

        let mut first = Chronology::new(&mut first_slots);
        let mut second = Chronology::new(&mut second_slots);

        let mut input = [0.0_f32; 59];

        for (index, slot) in input.iter_mut().enumerate() {
            *slot = f32::from_bits(0x8000_0000 | index as u32);
        }

        for length in [0, 1, 16, 17, 18, 35, 59, 3, 0, 9] {
            first.append(&input[..length]);

            for &sample in &input[..length] {
                second.advance(sample);
            }

            for age in 1..=17 {
                assert_eq!(first.integer_bits(age), second.integer_bits(age));
            }
        }
    }
}
