use transit_audio_delay::{Error, History};

fn main() -> Result<(), Error> {
    let mut storage = [0.0_f32; 5];
    let mut history = History::new(&mut storage)?;

    for input in [1.0_f32, 0.5, -0.25, 0.75, 0.0, -1.0] {
        let previous = history.read(1)?;
        let delayed = history.read_linear(2, 0.5)?;

        history.advance(input);

        let current = history.read(1)?;
        let half_sample_delay = history.read_linear(1, 0.5)?;

        println!(
            "input={input:6.3} previous={previous:6.3} \
             pre_advance_age_2_5={delayed:6.3} current={current:6.3} \
             half_sample_delay={half_sample_delay:6.3}"
        );
    }

    history.reset();
    println!("After reset, age one is {}", history.read(1)?);

    Ok(())
}
