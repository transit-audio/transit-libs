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

## Read several delays from the same block

Append each input block once. To read a delay of D samples, ask for
the block ending at age D+1. For a block of B samples, reserve at
least D+B history slots. Here a four-sample block and a two-sample
delay fit in six slots.

~~~rust
use transit_audio_delay::History;

let mut storage = [0.0_f32; 6];
let mut history = History::new(&mut storage).expect("nonempty storage");
let mut output = [0.0_f32; 4];
let delay = 2_usize;

for input in [[1.0_f32, 2.0, 3.0, 4.0], [5.0_f32, 6.0, 7.0, 8.0]] {
    history.append(&input);
    history
        .read_block(delay + 1, &mut output)
        .expect("delay and block fit the history");
    println!("input={input:?} delayed={output:?}");
}
~~~

A read leaves history unchanged. Further reads can use different delays.
An oversized append retains the newest samples. An invalid age or extent
returns `InvalidAge` and leaves the output untouched. See the
[block decision](docs/adr/0002-block.md) for qualification criteria.
