# Level and gain conversion study

Use the existing portable exp2 with a prescaled constant as the first scalar
comparison for gain. Keep the higher precision signal path wherever its input
and history are binary64. No evidence here authorizes changing any consumer.

## Paired work

[Pair run](https://github.com/transit-audio/transit-libs/actions/runs/53151013322)
at 508417d. [All timings](pair_cost.csv) use ns per pair with the tier indexes
and sampling method in the [first study](README.md). Independently supplied
magnitude and reduction streams avoid assuming a particular dynamics law.
There is no state update, gain computer, interleaving of channels or detector.
These results cannot establish whether two loops may be split.

The level is 20 log10(x) floored at −144 dB. Input is a finite nonnegative
magnitude. Gain is zero for dB ≤ −144, otherwise 10^(min(dB,200)/20).
Set 0 uses synthetic positive levels and reductions in [−80,0]. Set 1
replaces two in eight magnitudes with zero and one with a subnormal. Set 2
uses zero magnitude and zero reduction. The packed implementation includes
the cost of conditioning inputs in caller scratch, scaling and restoring the
floor. The plain fast loop permits compiler vectorization.

Median ns per pair on default Rust 1.101.0 builds for set 0.

| Host | std scalar | Fast scalar | std 64 | Plain fast 64 | Packed fast 64 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Windows x64 | 12.96 | 8.55 | 10.09 | 2.93 | 1.83 |
| Linux x64 | 6.11 | 6.65 | 5.00 | 2.08 | 1.29 |
| Linux ARM64 | 17.35 | 16.91 | 14.45 | 3.31 | 3.57 |
| macOS ARM64 | 6.32 | 7.72 | 5.24 | 1.81 | 2.49 |
| macOS x64 | 28.26 | 15.47 | 25.04 | 4.01 | 2.74 |

Portable log10 and powf beat fast scalar on every host for set 2.
The extra edge trace (set 3) exposes a floor decision. Magnitudes with words
33877f47 through 33877f4c produce c3100000 (−144) with fast arithmetic.
The 68-digit reference rounds to c30fffff. Portable log10 followed by scaling
also reaches the floor at the first of these. Wide matched all sampled floor
decisions. A difference this small can still affect a discrete decision.

## Exhaustive single-input observations

[Scan results with witness words](exhaustive.txt) supersede the original sample
for maxima. Rust 1.99.1, Windows x64, optimized, normal floating-point environment.
Count both zero signs where applicable. The comparison evaluates **all input
words** within each indicated interval, with a binary64 reference. This is
a measured maximum against that reference. It provides neither a real-number
proof nor an exhaustive cross-target guarantee. Errors exclude results whose
reference magnitude is outside normal binary32 range, counted separately in
the file. Direction checks include those results. Zero reference requires zero
output. For square, cube and 3/2 use these figures only with normal outputs.

| Function | Input interval | Fast relative maximum | Fast unit maximum | Fast ULP | Wide ULP |
| --- | --- | ---: | ---: | ---: | ---: |
| exp2 | −126..127 | 6.60752e-7 | | 10 | 0 |
| log2 | positive normal | 3.41066e-7 | 3.93315e-6 octaves | 5 | 0 |
| gain | ±720 | 3.53638e-6 | 3.07165e-5 dB | 54 | 1 |
| gain | −80..0 | 9.91218e-7 | 8.60961e-6 dB | 15 | 0 |
| pitch | ±1440 | 4.15886e-6 | 0.007200 cents | 64 | 0 |
| pitch | ±96 | 8.58577e-7 | 0.001487 cents | 13 | 0 |
| power 0.7f32 | 2^-30..2^30 | 1.72995e-6 | | 26 | 1 |
| fourth root | positive normal | 8.94070e-8 | | 1 | 1 |
| square | positive normal | 5.95925e-8 | | 0 | 0 |
| square root | positive normal | 5.96047e-8 | | 0 | 0 |
| power 3/2 | positive normal | 1.17507e-7 | | 1 | 1 |
| cube | positive normal | 1.17998e-7 | | 1 | 1 |

Neither tier decreased within these one-input intervals. This finding does
not extend to variable power. At exponent 404fc3e4 the adjacent bases
4e800000 and 4e800001 drop eleven ULP, from 7027b923 to 7027b918.
At base 3fcf321e the exponent transition from 40800000 to 40800001
drops five. Both cross from fast to portable. Exclude this form from ramps.

## Scalar alternatives

On all negative binary32 words from −80 to −0 inclusive, portable exp2 had
the following maxima against 20 log10(output) in binary64. No backward steps.
The count column compares against the once-narrowed binary64 route.

| Index | Exponent evaluation | Peak dB error | Witness | Different outputs |
| --- | --- | ---: | --- | ---: |
| 0 | x × (log2(10)/20) in f32 | 3.62439e-6 | c29c4cc9 | 20,312,565 |
| 1 | x × (log2(10)/20) in f64 | 5.17602e-7 | c0c09b6d | 0 |
| 7 | (x × log2(10))/20 in f32 | 8.97890e-6 | c29a9a27 | 24,455,612 |

Prescaling changes rounding. Even the two f32 expressions require distinct
compatibility checks. The binary64 comparison starts from binary32 input.
It makes no prediction about narrowing a higher precision control stream.

## Recurrence scope

The four-ULP reversal in the earlier study applies to the two forms with
a binary32 **ratio**. With a binary64 ratio, initial value and accumulation,
the same 64-point witness ends 3f000038, 3f000039, 3f00003a. In 18 test
ramps the largest relative errors at lengths 16, 64 and 512 were 5.645e-8,
5.943e-8 and 5.955e-8. The 18 cases passed direction checks. This sample
does not establish monotonicity for arbitrary endpoints.
Test fine ramps across rounding boundaries before adoption.

## Follow-up measurements

The [comparison run](https://github.com/transit-audio/transit-libs/actions/runs/53152245418)
uses 4a613a1. Scalar rows measure one independent operation with no floor,
cap or detector logic. Index 2 is std powf, 3 is the fast exponential with
prescaling, 4 is 20 times std log10, 5 uses portable log10, 6 scales the
fast log2 and 8 uses portable powf. The other indexes match the table above.
The log inputs are positive and normal. Gain inputs span −80 to 0 dB.
Ratio rows include preparation of the binary64 factor and both anchors.

[Full costs](follow_cost.csv) include both compilers and both release targets
per host. Default-target stable medians in ns per scalar operation follow.

| Host | Gain prescaled f32 | Gain f64 | std powf | Fast gain | std level | Fast level |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Windows x64 | 2.22 | 3.09 | 6.25 | 3.38 | 3.58 | 3.44 |
| Linux x64 | 3.08 | 3.89 | 4.86 | 3.55 | 3.60 | 3.45 |
| Linux ARM64 | 5.28 | 6.63 | 7.36 | 6.58 | 7.85 | 6.10 |
| macOS ARM64 | 3.26 | 5.70 | 2.16 | 3.19 | 2.97 | 3.09 |
| macOS x64 | 6.40 | 9.57 | 14.98 | 9.78 | 14.68 | 7.67 |

Prescaled portable exp2 was faster than the new scalar gain approximation
on four hosts. Apple silicon favored std powf. Keep the level decision
separate. The pair and isolated measurements use different loops and
distributions, so adding the isolated times does not predict a processor.

Admit and reject rows use the first study kernel indexes. Change only the
central lane to zero for positive-domain operations, 128 for exp2, −721
for dB or 1441 for semitones. The raw vector dispatcher must report zero
packed elements in the latter block. This measures the whole-block fallback
cliff, not a worst-case execution time bound. The conditioned pair is a
different experiment and includes scratch traffic.

At width 64, changing one lane raised the default stable Windows log2
median from 0.40 to 2.77 ns per element and gain from 0.33 to 2.92.
On Apple silicon those pairs were 0.78 to 2.74 and 0.55 to 2.68.
Use the reject rows when pricing unrestricted blocks.

The negative control replays the unmodified trace before forcing the last
fast log addition and multiplication into one fused operation. On Windows
x64, log2(1.5) changed from 3f15c01a to 3f15c01b at record 24595.
The checker rejects the resulting trace. NaNs compare by class throughout.

## Replay

Use the original study command first to prepare the release archive. All
paths below are relative to tools/verification/power. Replace HOST with
the Rust host triple and TARGET with the repository target directory.

~~~sh
python probe.py --pair
python pair_accuracy.py TARGET/power/HOST/pair-base/trace.txt
python probe.py --follow
python ratio_check.py TARGET/power/HOST/follow-base/trace.txt
python scan.py
python scan.py --alternatives
python negative.py
python collect.py pair
python collect.py follow
~~~

The last two commands require the GitHub CLI and access to the original
job logs. They reproduce timing row order and values while the logs remain
available.
