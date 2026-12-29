# 0006 · Count excluded nonfinite lanes on request

Extend [0001](0001-contract.md) and [0005](0005-exact.md). Silence in
a window cannot identify a nonfinite lane. Count nonfinite samples in
the offered frame, even in zero-weight channels. Keep the existing push
and window reduction unchanged. The optional call scans at most 64 lanes
once more. No allocation or retained counters. Existing calls need no change.

Report the count independently of acceptance, even after terminal storage
exhaustion or live histogram saturation. Neither state is a numerical fault.
For finite f32 inputs and weights, fewer than 2^18 frames per step and
64 channels, a weighted step sum is below 2^409 even before dividing.
Even summing four steps and accumulating 2^64 blocks fits in f64.
No tiny-state flush is performed. Test bit equality across steps, resets,
excluded lanes and storage exhaustion. Revisit if measured overhead or
a new window definition changes these assumptions.
