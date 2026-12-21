# 0004 · Skip trailing zero-weight channels

A monitor can use one fixed-capacity meter across layouts under
[0003](0003-weight-reset.md). A stereo caller with capacity 16 then
pays for 14 silent lanes on every frame. In a 48 kHz synthetic test on
Windows x86-64, Rust 1.99.1, the median cost with cached readings every
128 frames was 8.00 ns/frame for that layout and 3.14 for capacity two.
An experimental suffix skip took 3.19. These figures exclude filtering.

Extend [0002](0002-channel-energy.md) to store the end of the weighted
prefix at construction and successful weight replacement. Use a byte
each for this index (0 through 64) and the number of filled steps
(0 through 4). At capacities up to eight, keep a constant loop bound.
For larger capacities use the prefix length, including for a fully
weighted layout. A separate full-width branch slowed dense capacity 16
by about 6% in a paired test on the same host. A runtime bound at every
capacity slowed dense six-channel input by 6.5%.
Keep internal zero weights in the loop. Always advance the step even
if all weights are zero. Keep the saturated counter check first.

[0001](0001-contract.md) specifies the per-channel sum. Its private
storage may omit trailing sums that cannot affect the result. Each finite
f32 magnitude is below 2^128. After widening, squaring and at most 153,600
additions, the sum is finite in f64 with ample headroom. Nonfinite inputs
contribute zero. The sum starts at positive zero and stays nonnegative.
Multiplication by either sign of zero therefore gives the same signed
zero as multiplication of the omitted sum by that weight. Retain every
multiply, divide and ordered add at step completion. No weight can
become active without a fresh measurement.

A mask adds work for interior holes. A finite-only entry would transfer
a validation obligation to callers. Accepting precomputed sums would
also lose control of sample order. Keep the API, nonfinite handling,
allocation policy and dependencies unchanged. Rejection leaves every
field intact. No consumer migration is required.

Compare all public readings and counts against a full traversal. Include
signed zeros, nonfinite samples, partial steps, saturation, resets and
layouts that expand again. Measure padded and dense costs separately,
and check actual callback cost before adoption. Reopen if dense paths
regress materially, if a consumer needs different missing-channel
semantics or if weights can change without reset.
