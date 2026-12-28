#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use transit_audio_delay::{Error, History};

#[derive(Clone, Copy, Debug)]
pub struct Control {
    pub age: usize,
    pub phase: f32,
}

#[inline(never)]
pub fn moving_one(history: &mut History<'_>, input: &[f32], controls: &[Control], output: &mut [f32]) -> Result<(), Error> {
    assert_eq!(input.len(), controls.len());
    assert_eq!(input.len(), output.len());

    for ((&sample, &control), destination) in input.iter().zip(controls).zip(output.iter_mut()) {
        *destination = history.read_linear(control.age, control.phase)?;
        history.advance(sample);
    }

    Ok(())
}

#[inline(never)]
pub fn moving_four(history: &mut History<'_>, input: &[f32], controls: &[[Control; 4]], output: &mut [[f32; 4]]) -> Result<(), Error> {
    assert_eq!(input.len(), controls.len());
    assert_eq!(input.len(), output.len());

    for ((&sample, taps), destination) in input.iter().zip(controls).zip(output.iter_mut()) {
        let first = history.read_linear(taps[0].age, taps[0].phase)?;
        let second = history.read_linear(taps[1].age, taps[1].phase)?;
        let third = history.read_linear(taps[2].age, taps[2].phase)?;
        let fourth = history.read_linear(taps[3].age, taps[3].phase)?;

        *destination = [first, second, third, fourth];

        history.advance(sample);
    }

    Ok(())
}
