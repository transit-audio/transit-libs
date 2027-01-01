# Power study 1

See the [consumer comparisons and exhaustive scans](dynamics.md) for the current
decision. Variable power is **not monotone** at fallback boundaries. Do not use
it for ramps. The distributions below describe the original samples.

Research only. No public API or release change. [Native run](https://github.com/transit-audio/transit-libs/actions/runs/53149621341) at 41fec82.
Use Python 3.12 and Rust 1.90.0 or 1.101.0 from the workspace root.

```sh
python tools/verification/power/probe.py
python tools/verification/power/accuracy.py target/power/HOST/base/trace.txt
python tools/verification/power/ramp_check.py target/power/HOST/base/trace.txt
```

Replace HOST with the native Rust host triple. The study dispatch in native-dsp.yml stays on this branch.
The standalone harness uses const indexes only to instantiate the comparisons. Keep any future
approximate entry points explicitly named and separate from the current portable functions.

## Decision evidence

Start with independent blocks of dB values if a consumer can actually supply them. Retain scalar
baselines for dependent samples. No general substitution or claim about end-to-end savings.
Median ns per result, default target, Rust 1.101.0. P is portable powf, S is std powf,
F is the inexpensive scalar or plain Rust block, V is explicitly packed F including selection.

| Native host | P scalar | S scalar | F scalar | P 64 | S 64 | F 64 | V 64 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Windows x64 | 36.58 | 8.03 | 4.55 | 34.15 | 6.24 | 1.82 | 0.51 |
| Linux x64 | 25.40 | 3.14 | 3.42 | 25.80 | 3.03 | 1.22 | 0.26 |
| Linux ARM64 | 46.68 | 7.65 | 7.07 | 46.50 | 7.22 | 1.82 | 1.20 |
| macOS ARM64 | 42.24 | 2.59 | 3.54 | 40.69 | 1.95 | 0.82 | 0.61 |
| macOS x64 | 58.23 | 12.16 | 6.82 | 58.31 | 11.52 | 2.44 | 0.79 |

[cost.csv](cost.csv) contains both compilers, both optimized builds, scalar and 16/64/512,
with job ID, minimum, median and median absolute deviation in ns per element. Generated
from the cost and reuse log rows in order under each base/tuned marker. Eleven rotating
batches of 65536 results after two warmups. Hosted load uncontrolled. No claim of significance
for small differences. Scalar includes a non-inlined call. A compiler may specialize constant
exponents in either baseline. Plain blocks permit compiler vectorization without requiring it.

- cost kernels 0..10 in order are exp2, log2, dB gain, semitone ratio, variable power,
  power 0.7f32, fourth root, square, square root, power 3/2, cube. Tiers 0..4 are F,
  wide, portable, std, V. V width one pays for dispatch and executes scalar.
- reuse rows 0 and 1 measure an indirect control and selector call per block. Multiply by
  width for ns/call. At 64 the two medians differed by less than 0.42 ns/call on all five
  default stable hosts. The sign varies. Do not subtract that noisy difference as a universal
  cost. NEON can be known at compile time. Full dispatch also checks lengths, domain and tail.
- reuse 2..4 compare preparing log2(1.75) once per block, scalar F with no hoist across
  calls and portable. At 64, preparation plus evaluation cost 3.04–6.44 ns/result versus
  8.94–17.18 for repeated F. Preparation preserves F bits for the same admitted base
  and exponent. Caching an unchanged final value preserves its original bits too.
  Changing from powf to the composition generally changes bits.
- reuse 5..7 compare direct wide log-linear placement, a binary32 geometric recurrence
  and binary64 accumulation of the same rounded factor. See drift below.

## Numerical scope

Derived here from the exponential Taylor series and ln(m) = 2 atanh((m-1)/(m+1)).
No external kernel source. Portable baseline and fallbacks use the workspace's locked
libm via transit-math-portable. std is a cost comparator only. The independent reference
uses Python Decimal at 68 significant digits on exact binary32 inputs with explicit
nearest-even midpoint selection. This is sampled evidence, not a correct-rounding proof.

| Kernel | Fast region | F sampled relative peak | Wide sampled relative peak | F sampled unit peak |
| --- | --- | ---: | ---: | ---: |
| exp2 | −126 to 127 | 6.31e-7 | 5.88e-8 | |
| log2 | positive normal | 1.13e-7 | 5.90e-8 | 3.82e-6 octaves absolute |
| dB gain | ±720 dB | 3.38e-6 | 5.93e-8 | 0.00002931 dB |
| semitones | ±1440 | 4.12e-6 | 5.86e-8 | 0.00712 cents |
| variable | 2^-30 to 2^30, exponent ±4 | 4.84e-6 | 5.93e-8 | |
| fixed 0.7f32 | same bases | 1.58e-6 | 5.88e-8 | |

[accuracy.txt](accuracy.txt) includes nearest-rank p50/95/99, maxima, largest distance
in representable steps, and the relative-error witness index. Unit columns are dB,
cents or otherwise absolute output error. 7792 inputs per kernel, including 3696 from
the timing distributions and 4096 broader cases. Exponents in the broad variable
set are in [−4,4). Root and integer specializations use the same arithmetic at both
tiers. Their broad sample uses exponents of the base from −30 through 29. Do not
extend relative-error observations through overflow or gradual underflow.

F uses a nonnegative degree-six polynomial on a unit interval, with the remaining
series mass placed in the last coefficient. Rounded Horner operations are nondecreasing
within each interval. Wide uses degree eleven centered on the nearest integer.
The log uses odd terms through nine or nineteen on [0.75,1.5). No decreases in
8,388,608 adjacent mantissa steps at either tier. No reversals around the sampled
integer/half-integer seams or log folds. Worst adjacent relative steps at tested seams
were 5.32e-6 or less for exp2 and 1.063e-5 for gain and pitch. Absolute log fold step
at most 4.77e-7. These include input spacing. No universal continuity or audibility claim.
Variable-power join failures are pinned in `follow.rs`.

Outside the rectangle, exp2, log2 and variable powers delegate to portable, including
signed zero, subnormal, negative and exceptional inputs. Gain and pitch use portable
exp2 on a scaled exponent, allowing zero or infinity. No audio floor or cap.
Fixed 0.7 uses portable log2 and exp2 outside, with either zero mapped to +0 and either
infinity to +infinity. Roots and 3/2 map zeros to +0, negative nonzero inputs to NaN
and +infinity to itself. Square and cube multiply with ordinary IEEE signs and range.
NaNs compare by class. The 400 edge pairs check reproducibility separately from accuracy.

## Reuse and drift

Both ramps include the end. Start and end use direct wide evaluation, with no accumulated
drift at either endpoint. They are approximate transcendental values. Re-anchor every
block from absolute positions. For normal intermediates with ratio and initial value
rounded once from exact values, u = 2^-24 gives a relative bound (1+u)^(2k+1)−1
after k binary32 products. For the actual computed factor and start, substitute their
relative errors r and a to get (1+a)(1+r)^k(1+u)^k−1. For double products replace the
last u by 2^-53 and include one final binary32 rounding. Test blocks span up to 512
samples, with at most 510 interior steps and a directly computed endpoint. At 512 the
ideal single-round bound is below 6.1e-5. Observed maxima for binary32 were 5.42e-7,
2.61e-6 and 1.73e-5 respectively. Even double accumulation reached 1.71e-5 because
ratio rounding persists. A fresh direct endpoint can introduce a final step. Avoid a
recurrence when exact per-position bits or monotone fine ramps are required.

### Rejected for monotone ramps

The direction check found a reversal in **both** accumulator widths. On the rising
64-point ramp from −1 to binary32(−0.99999) in log2 units, outputs 62 and 63 have
words 3f00003e and 3f00003a. The last step goes down four ULP. All 72 recorded
endpoints agree with the independently rounded reference. Re-anchoring fixes drift
at the endpoint but cannot prevent overshoot before it. For monotone automation
evaluate absolute positions directly and verify direction on the consumer path.

Conditional planning limits from ramp_check.py assume normal arithmetic and a
relative error at most 2^-24 + 1e-11 in each prepared anchor and ratio. This
allowance is an assumption, not a proved polynomial bound. The largest inclusive
block lengths certified by that inequality for relative budgets 1e-6, 1e-5 and
1e-4 are respectively 9, 85 and 840 for binary32 accumulation and 16, 167 and
1677 for binary64. Only lengths 16, 64 and 512 were measured. None of these
error budgets guarantees direction.

## Reproduction limits

All ten native jobs matched the same trace in debug, optimized baseline and tuned builds.
Round to nearest, gradual underflow, no implicit contraction. Tuned x64 enables AVX2
and FMA. ARM64 has baseline NEON and fused instructions available in both builds.
This does not emulate ARM without FMA. Each kernel must return 512 packed lanes on
a full admitted block and match the scalar words including irregular tails. Execution
is checked at the intrinsic loop, without instruction counter sampling. All unsafe
operations reside in the research-only lanes module. No production dependency, public
dispatch mechanism or change to the existing numerical contract.
