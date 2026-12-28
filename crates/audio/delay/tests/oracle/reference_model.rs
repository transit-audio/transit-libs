// Test-only chronological model.
// Index zero is the oldest logical sample.

#[derive(Clone, Debug)]
pub struct Reference {
    samples: Vec<u32>,
}

impl Reference {
    pub fn new(capacity: usize) -> Result<Self, ()> {
        if capacity == 0 {
            return Err(());
        }

        Ok(Self { samples: vec![0; capacity] })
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

    pub fn integer(&self, age: usize) -> Result<f32, ()> {
        if age == 0 || age > self.samples.len() {
            return Err(());
        }

        let index = self.samples.len() - age;
        Ok(f32::from_bits(self.samples[index]))
    }

    pub fn linear(&self, age: usize, fraction: f32) -> Result<f32, ()> {
        if age == 0 || age > self.samples.len() {
            return Err(());
        }

        if fraction == 0.0 {
            return self.integer(age);
        }

        if !(fraction > 0.0 && fraction < 1.0) || age == self.samples.len() {
            return Err(());
        }

        let index = self.samples.len() - age;
        let a = f32::from_bits(self.samples[index]);
        let b = f32::from_bits(self.samples[index - 1]);

        Ok(ordered_interior(a, b, fraction))
    }
}

pub fn ordered_interior(a: f32, b: f32, fraction: f32) -> f32 {
    let complement: f32 = 1.0_f32 - fraction;
    let first: f32 = complement * a;
    let second: f32 = fraction * b;
    first + second
}
