# 0001 · Single-sample control smoothing

Gain, Trim and multiband controls share one value per frame. A block power
can change the rounding and landing sample. Use one f32 step per frame.
Coefficient preparation, time units, ramps and attack/release stay outside.

Public `Smoother` owns a current value, target and supplied decay factor.
`Smoother::new(value: f32, coefficient: f32) -> Option<Self>` starts
settled. Accept finite values and finite coefficients in [0, 1), including
negative zero. Reject one even if it came from rounding. No clipping.
`set_target(f32) -> bool` accepts a finite target only when current minus
target is representable as a finite f32. `set_coefficient(f32) -> bool`
uses the constructor's coefficient rule. Rejection returns false without
mutation. Each successful setter changes only its named field.
Expose read-only `value()`, `target()`, `coefficient()` returning f32 and
`is_settled() -> bool` using numerical equality. `snap()` copies target bits.

`step() -> f32` returns the post-step value. If already equal, preserve
current bits, including the sign of zero. Otherwise zero decay lands on
the target. For positive decay evaluate the residual (current minus target),
scale by the coefficient, then add the target, rounding each operation to
f32 with no fusion. Land on the exact target if the candidate equals the
previous current value or if its absolute distance from target is at most
`1e-6 × (1 + abs(target))`, also rounded per operation. The state never
advances on a read. Test stalls, retargeting, signed zeros and empty input.
Explicit snap can normalize a signed-zero difference. Do not substitute for
block advance. Reopen for different settling rules or precision.
