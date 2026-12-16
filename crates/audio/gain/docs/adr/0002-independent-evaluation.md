# 0002 · Shared gain evaluation and channel balance

Extends [0001](0001-gain-and-pan.md). Its limits, precision, operation order
for the transcendental functions and compatibility guarantees remain in force.

## Context

The extracted implementation carried branches from earlier DSP code. The
five public operations need one amplitude calculation. Caller-specific cap
types, extra math backends and mixer policy would add no capability.

## Decision

Select the level in its input precision before any widening. For an
exactly representable cap the selection commutes with exact widening.
Only evaluate an amplitude above the floor. An unordered comparison
fails that test. Share the exponential and narrow only at the requested
boundary. The first candidate widened before selection and classified
every inverse input. Both conversions slowed down on the same driver
on a Ryzen 5 5600X. Keep a single positive finite range check for the inverse.
Use the native minimum after the silence test. Leave the larger stereo
function to the compiler's inlining decision. Benchmark the whole public
surface together because changing inlining can affect neighboring code.
Avoid integer reinterpretation of the level to implement a floating cap.

Handle zero, NaN and infinity before taking the inverse logarithm.
Returning the floor directly for zero avoids evaluating a logarithm whose
negative infinity would be floored. For the interior balance law, attenuate
each side by just the displacement toward the opposite side. A displacement
away from the center on the same side leaves that channel at unity. Clipping
that displacement to zero before subtraction is exact. On the attenuated
channel the original rounded arithmetic is preserved. Use explicit hard
ends, center NaN positions and retain the angular formula for shaped laws.

## Alternatives and evidence

A mirrored half-angle approximation risks different rounding near a hard
end. A platform power function would sacrifice portability. Use independent
decimal tables and a portable single-precision counterexample for the rounding
test. Compare prior outputs separately, outside the distributed code.

Keep [grid checks](../../tests/gain.rs), [midpoint checks](../../tests/gain_f64.rs)
and the [near-tie survey](../../tests/near_tie.rs). Compare each law and
conversion against the same benchmark inputs on the same host. No consumer
migration is required. Reopen on any unexplained bit change, sustained timing
regression, new cap or change in arithmetic guarantees.
