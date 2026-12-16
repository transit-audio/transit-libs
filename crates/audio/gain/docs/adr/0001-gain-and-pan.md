# 0001 · Gain and pan rounding

**Status** · Inherited from [Transit 0055](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/docs/adr/0055-portable-math.md) §2.9 and its
[Transit 0058](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/docs/adr/0058-one-gain-path-for-the-mixer.md) gain amendment.

## Why

A single-precision product can lose enough information to miss an exact gain
such as 10 at +20 dB. Narrowing a double-precision control input before the
conversion can also move it across a rounding midpoint.

## Decision

Use the [portable arithmetic](https://github.com/transit-audio/transit-libs/blob/7373ece8ccd88185cbdb39bb357e8b5dc3cccaa5/crates/math/portable/docs/adr/0001-portable-arithmetic.md) functions and the
original double-precision conversion literals. Preserve the following order.

| Function | Contract |
| --- | --- |
| `db_to_gain` | NaN and levels at or below −144 dB return positive zero. Clamp higher inputs at +200 dB, including positive infinity. Evaluate `exp2(d * DB_TO_LOG2_F64)` in double precision and round once to `f32`. |
| `db_to_gain_f64_unrounded` | Apply the same silence rule, then cap the double-precision input before evaluating the same expression. Return the computed `f64` without a final narrowing conversion. |
| `db_to_gain_f64` | Cast that result to `f32` once. Keep the numeric cap parameter. Only +12, +24 and +48 dB are qualified. Cap names belong only in tests. |
| `gain_to_db` | Ignore the sign, multiply the portable double-precision base-two logarithm of the magnitude by `LOG2_TO_DB_F64`, narrow once and floor at −144 dB. NaN and zero return the floor. Either infinity returns `f32::MAX`. |

For the single-precision input grids at 0.01 and 0.1 dB from −144 through
+48 dB, require the correctly rounded gain above the silence floor. Interpret
each input as the represented `f32` value. Construct the hundredth-dB grid
as `k as f32 / 100.0` for integer indices −14,400 through 4,800. Take every
tenth point for the other grid. Repeated addition would accumulate error. Require exact 1, 10 and 100 at
0, +20 and +40 dB. Off-grid values can miss correct rounding by one step.

For double-precision inputs above the floor with a qualified cap, the narrowed
gain must be faithfully rounded, one of the two `f32` neighbors bracketing
the exact capped gain. The intermediate `f64` itself is an approximation.

For `pan_gains`, center a NaN pan and clamp to [−1, 1]. Return exactly
(1, 0) and (0, 1) at the ends. The 0 dB law uses linear balance. For −3,
−4.5 and −6 dB, use the cosine and sine of `(pan + 1) * (π / 4)`, each
clamped below at zero and raised to `center_db / -3.0103` in double precision.
Round each channel once. Preserve the decimal reference used by Transit.

## Alternatives, verification and reopening

The [gain tests](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/tests/gain.rs) include a single-precision negative
control. Keep the independent gain and pan tables, symmetry and monotonicity
checks, and the grid round-trip bound of 0.000001 dB plus one input ULP.
Check [adversarial midpoints](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/tests/gain_f64.rs), consecutive inputs,
plateaus, both infinities and NaNs. Run the [near-tie survey](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/tests/near_tie.rs)
in release separately. Record its findings without extending the grid guarantee.

Reopen for a new cap domain, changed law, constant, floor, intermediate
precision or approximation. Compare both accuracy and cost before introducing
a faster alternative. Keep mixer routing and automation outside this library.

Adapted from [math 0002](https://github.com/transit-audio/transit-libs/blob/7373ece8ccd88185cbdb39bb357e8b5dc3cccaa5/crates/math/docs/adr/0002-gain-and-pan.md).
