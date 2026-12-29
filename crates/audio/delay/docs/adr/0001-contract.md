# 0001 · Sample age and fractional precision

## Contract

One exclusively borrowed slice holds one channel. Its nonzero length
is the capacity in samples. Construction and reset give logical positive
zero at every age in constant time. Neither operation promises to erase
physical storage. History can be several megabytes long, so clearing it
on each transport discontinuity would make work depend on the duration.

Immediately before advancing with x[n], age k reads x[n-k]. Afterward
it reads x[n+1-k]. Ages start at one. Zero delay uses an advance followed
by age one. The caller owns feedback causality. Taps never advance the
history. An integer tap or either sign of zero fraction returns just
the selected bits. An interior fraction requires one older neighbor.

## Arithmetic decision

For fraction f strictly between zero and one, a at age k and b at age
k+1, round the subtraction 1-f, the two products (1-f)a and fb and their
sum separately to binary32, nearest ties to even with gradual underflow.
No clipping, contraction or reassociation. For nonfinite inputs follow
IEEE arithmetic and compare interior NaNs by classification. Keep age
and phase separate so increasing the integer age never consumes phase bits.

Let M be the greater absolute sample magnitude. For finite neighbors with
M at most half the largest finite binary32, bound absolute error from the
real weighted sum by 4uM + 4e, where u = 2^-24 and e = 2^-150. The
subtraction produces a normal weight. Each exact term has at most three
successive relative rounding errors and the exact weights sum to one.
Thus the relative contribution in amplitude units is at most
((1+u)^3 - 1)M < 4uM. The products and addition contribute at most
(3+2u)e through underflow. The magnitude restriction leaves room for
all intermediate results. Larger magnitudes retain the same operations
without a finite-result guarantee. Cancellation precludes a uniform
relative accuracy claim.

Widening to binary64 would support a tighter error bound and larger
finite inputs. On Rust 1.99.1 with optimization, Cortex-M4 and
thumbv7em-none-eabihf, isolated weighted expressions compiled to eight
instructions with no calls for binary32 and 39 instructions including
eight software calls for binary64. Counts include entry and return and
exclude helper bodies, indexing and validation. No hardware timing was
taken. Use one binary32 definition across targets. Reopen if a consumer
requires the wider domain or a different interpolation response.

## Provenance and adoption

The behavioral requirements were frozen before independent authorship.
Separate production and qualification roles received the same contract.
The qualification role owns its model and synthetic inputs. The public
declarations bind tests after independent derivation. No application
source, historical implementation or application fixtures are inputs.
The boundary is enforced by instructions and logged input and tool
review. It does not claim operating-system isolation.

Before migration, choose the advance order explicitly, test impulse
timing and measure the complete consumer loop. Keep modulation, feedback
and all unit conversions in the consumer.

## Pre-adoption clarification

Expose the borrowed slice length as a constant-time capacity query.
Use non-exhaustive error variants so future operations can describe
additional failures. Callers must handle unknown rejections as failures.
For linear reads, reject an out-of-range integer age first with
`InvalidAge`. Then reject an invalid fractional control with
`InvalidFraction`. Finally reject a valid nonzero fraction at the oldest
age with `InvalidAge`. These checks preserve the existing decisions
and make their precedence observable.

Permit cross-crate inlining of hot operations. Inspect optimized code
from an external consumer and measure moving taps separately from the
fixed oldest-age comparison. Reopen if code size or timings regress.

### Moving taps

The initial inline hint left one call per fractional tap on Windows
x64 and Cortex-M4. Request mandatory inlining for the linear tap in
this candidate. Six alternating pairs of optimized external consumers
on Windows x64, Rust 1.99.1, yielded median time ratios of 0.66 for
one moving tap and 0.62 for four. See the [measurements](../qualification.md#moving-taps).
The Cortex-M4 probe grows from 303 to 423 static instructions across
the two wrappers and their shared tap body. Revisit if another target
regresses, flash use is prohibitive or compiler behavior changes.

[Decision 0002](0002-block.md) adds block operations with the same age convention.
