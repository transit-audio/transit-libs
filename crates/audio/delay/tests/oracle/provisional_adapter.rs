pub use transit_audio_delay::Error;

use transit_audio_delay::History;

pub struct Subject<'a> {
    inner: History<'a>,
}

impl<'a> Subject<'a> {
    pub fn new(storage: &'a mut [f32]) -> Result<Self, Error> {
        History::new(storage).map(|inner| Self { inner })
    }

    pub fn capacity(&self) -> usize {
        self.inner.capacity()
    }

    pub fn reset(&mut self) {
        self.inner.reset();
    }

    pub fn advance(&mut self, sample: f32) {
        self.inner.advance(sample);
    }

    pub fn integer(&self, age: usize) -> Result<f32, Error> {
        self.inner.read(age)
    }

    pub fn linear(&self, age: usize, fraction: f32) -> Result<f32, Error> {
        self.inner.read_linear(age, fraction)
    }
}
