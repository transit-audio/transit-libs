# 0008 · Observe nonfinite fractional reads

Extend [0001](0001-reader.md). Even finite inputs can overflow the f32
sum before final rate scaling. Constant f32::MAX at x = 32, q = 2 is
a regression witness. Wider accumulation changes bits. Retrying would
read an arbitrary source twice and could see different samples.

Offer read_frame_with_status beside the unchanged read and read_frame.
Observe the same requested taps, including zeros in the coefficient
table, once in source order. Reduce one input flag and examine output
words after scaling. Contaminated input takes precedence over overflow.
No simultaneous cause is inferred. Keep finite results unchanged. Replace
only nonfinite outputs with 0x7fc00000. Either failure invalidates the
whole frame for use. Leave the response to the caller. No heap, locks,
per-channel scratch or additional source traversal. Use accepts separately
for position and rate. A refused read produces finite silence.

## Sufficient domain

For M = f32::MAX and input peak B <= M/128, finite samples cannot overflow
this reader under nearest-even with gradual underflow. This is sufficient,
never enforced. Larger inputs can work. The bound of 105 for unit input
is deliberately loose and does not predict audio levels.

For j = 0 to 15 add the maximum absolute stored T on indices 512j through
512(j+1) inclusive to the maximum absolute stored D on the same indices
excluding the last. The sum over bins is below 1.58 (target fixture).
This bounds the absolute interpolants before rounding since the rounded
fraction is in [0,1]. On either side of x, one bin spans at most 32 frames
plus rounding. For taps with distance below 513 frames, the subtraction
and division by max(1,q) each round with relative error at most 2^-53
plus a subnormal residual. Even rescaled to frames each endpoint moves
less than 1e-10. Hence fewer than 33 frames of width and at most 33
integer positions per bin per side. [Exact strides](0002-strides.md)
preserve the same coordinates.

Counting even the center twice gives 66 times 1.58 = 104.28 before
rounding. For each term allow two interpolation roundings, a product,
and up to 1056 additions. The factor (1 + 2^-24)^1059 is below 1.000064.
An extra 2^-149 per rounding adds at most that factor times
(2112 B + 2112) times 2^-149. Thus every prefix fits below
105 B + 1e-40. Applying this estimate before each rounding excludes
overflow by induction. Final scaling is at most one. Recheck on any
table, support, rate or arithmetic change. Revisit the frame status if
a consumer needs simultaneous causes or per-channel attribution.
