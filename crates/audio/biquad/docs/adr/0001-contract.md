# 0001 · Normalized second-order section

Legacy EQ, sidechain filtering and reverb need independent channel state.
Keep coefficient design, stability checks and sample-rate policy with
callers. A state-variable filter has different memories and is out of scope.

`Coefficients::new(numerator: [f32; 3], feedback: [f32; 2]) -> Option<Self>`
accepts only finite normalized [b0,b1,b2] and [a1,a2] with implicit a0=1.
Use a copyable coefficient value. `Biquad::new(coefficients: Coefficients)`
starts with two positive-zero memories. `set_coefficients(Coefficients)`
preserves memories. `reset()` clears only memories. `state() -> [f32; 2]`
reports them in first, second order.

`process_sample(x: f32) -> f32` uses transposed direct form II. Output
is b0 times x plus the old first memory. The next first memory is
(b1 times x minus a1 times output) plus old second memory. The next second
memory is b2 times x minus a2 times output. Round after each operation
in f32 without fusion. Nonfinite output clears both memories and returns
positive zero. Independently replace each nonfinite new memory or magnitude
at or below 1e−25 with positive zero. Do not flush or clip finite output.
`process_block(&mut [f32])` works in place, exactly like successive samples,
including empty blocks. Check swaps, impulse tails, extreme finite values,
recovery and partitions before adoption. Reopen for another realization.
