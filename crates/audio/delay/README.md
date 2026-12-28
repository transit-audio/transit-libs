# transit-audio-delay

Store one channel in a caller-owned slice and read multiple taps without
advancing time. The slice length is the maximum integer age. Construction
and reset make every tap silent in constant time. Neither clears storage.
The library uses safe Rust, no allocator and no dependencies.

## Read a half-sample delay

Before advancing, age one is the previous input. After advancing, age
one is the current input. A fractional tap at age one with phase 0.5
then gives equal weight to the current and previous samples.

~~~rust
use transit_audio_delay::History;

let mut storage = [0.0_f32; 5];
let mut history = History::new(&mut storage).expect("nonempty storage");

for input in [1.0_f32, 0.5, -0.25, 0.75] {
    let previous = history.read(1).expect("valid age");
    history.advance(input);
    let delayed = history.read_linear(1, 0.5).expect("valid linear tap");
    println!("input={input} previous={previous} half_sample_delay={delayed}");
}

history.reset();
~~~

Run `cargo run -p transit-audio-delay --example taps` from the workspace.
Integer taps preserve every stored bit. Both signs of zero phase take
the integer path. A nonzero phase requires an older neighbor. Keep
feedback and smoothing in the caller.

Under qualification. The [block comparison](docs/qualification.md#coordinator-measurements)
favors contiguous copies for fixed block compensation on Windows x64.
See the [contract and provenance](docs/adr/0001-contract.md)
for the operation order, finite accuracy range and adoption criteria.
