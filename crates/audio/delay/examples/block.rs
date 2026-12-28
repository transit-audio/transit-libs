use transit_audio_delay::{Error, History};

fn main() -> Result<(), Error> {
    let mut storage = [0.0_f32; 7];
    let mut history = History::new(&mut storage)?;

    let delay = 2_usize;
    let mut output = [0.0_f32; 4];

    for input in [[1.0_f32, 2.0, 3.0, 4.0], [5.0_f32, 6.0, 7.0, 8.0], [9.0_f32, 10.0, 11.0, 12.0]] {
        history.append(&input);
        history.read_block(delay + 1, &mut output)?;
        println!("input={input:?} delayed={output:?}");
    }

    history.append(&[13.0, 14.0, 15.0, 16.0, 17.0, 18.0, 19.0, 20.0]);

    let mut tail = [0.0_f32; 3];
    history.read_block(1, &mut tail)?;
    println!("Retained tail={tail:?}");

    history.reset();
    history.read_block(1, &mut output)?;
    println!("After reset={output:?}");

    Ok(())
}
