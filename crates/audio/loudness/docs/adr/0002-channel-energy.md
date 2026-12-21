# 0002 · Independent per-channel energy updates

[0001](0001-contract.md) makes nonfinite samples contribute zero to each
nonnegative sum. Selecting positive zero before widening lets the compiler
pack independent channel operations without reordering time or the final
channel reduction. Adding positive zero leaves an existing nonnegative
sum unchanged, including the initial positive zero. Even the largest
finite f32 squared and accumulated for one step fits in f64.

The [native study](https://github.com/transit-audio/transit-libs/blob/c93cac5638ff6eb2ce878d11e4a26b661e1af127/docs/migrations/simd-feasibility.md)
found gains for multiple channels and variable mono timings. Keep one
safe Rust loop. Avoid architecture-specific code, new dependencies,
dispatch, extra buffers and an additional caller API. Keep the same
public contract, layout and initialization. No caller migration is needed.
Check per-channel sums against a skipping reference, compare the shared
fixtures and measure the public method on native targets. Revisit if
scalar targets regress or the implementation requires different rounding.

[0004](0004-weighted-prefix.md) extends the loop to skip trailing zero weights.
