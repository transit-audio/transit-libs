# 0005 · Individual-block gating for offline programmes

Extends [0001](0001-contract.md). Keep its allocation-free live histogram
and all live results. A level change amid many near-threshold blocks
can move an entire bin across the relative gate. In the 48 kHz sine
regression this changes integrated loudness by 22.56 LU. Narrower bins
move the counterexample. Offline reporting can instead retain energies.

## Decision

ExactIntegrated shares the live meter’s validated configuration, ordered
step and window reductions, nonfinite rule, and portable final conversion.
Exact refers to membership for the resulting binary64 block energies.
It does not imply real-number sample arithmetic or correctly rounded
transcendentals. As in 0001, four rounded steps define a block. At 11,025
Hz that gives 4,412 frames instead of 4,410. Use rates divisible by ten
for integral 100 ms boundaries. Upstream filters and layout remain external.

Apply [BS.1770-6 Annex 1 equations 6 and 7](https://www.itu.int/rec/R-REC-BS.1770-6-202612-I/en)
to individual blocks. Exclude energies at or below 10^(-6.9309).
For the N remaining blocks compare 10 × N × E strictly against their
sum, without rounding either side or subtracting rounded decibels.
Sum survivors exactly, convert from high to low limbs in binary64,
divide by the surviving count and convert to LUFS. Return no reading
when the absolute gate admits nothing. There is no upper histogram cap.

All admitted words are positive normals with exponent at least -24.
Thus they are multiples of 2^-76. Even allowing a factor of two for
rounding in the bounded reductions, 64 channels of squared finite f32
samples times finite f32 weights stay below 2^391. A 64-bit count times
ten raises this to less than 2^459. In units of 2^-76, nine 64-bit words
suffice. No general arbitrary precision dependency is needed.

## Resources and migration

Supply one f64 per complete block, including silent ones. No storage
for partial tails. A missing slot permanently fails the measurement
until the caller starts again. No allocation, truncation or silent fallback.
A slice bounds both storage and finalization work. At 48 kHz one hour
uses 35,997 slots, 24 hours 863,997. A second pass over the same samples
could avoid the list but would repeat filtering and require exact replay.
A second render can change the programme. Prefer a single pass over audio
and two bounded passes over memory. No changes to existing callers.

## Qualification and reopening

Check the independent rational witness, strict gate ties and neighbors,
range extremes, capacity boundaries, partial frames, layouts and the
existing bit fixtures. Compare native execution and memory on supported
targets. Reopen for a measured storage or runtime conflict, different
window policy, or a consumer able to guarantee deterministic replay.

[0006](0006-measurement.md) adds a separate unweighted input profile.
