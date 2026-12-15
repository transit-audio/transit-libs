# 0003 · Batched fractional distances

The [exact stride](0002-strides.md) is unavailable at most fractional
rates. At 16.47 source frames per output frame the scalar stereo reader
took 2,291 ns per frame on Windows. The entire clip budget at 48 kHz is
about 1,716 ns. Replacing division with multiplication by a reciprocal
can change the interpolated coefficient.

For at least 128 taps on the per-tap path, compute eight independent
scaled distances at a time, then split them into indices and fractions.
Keep the original per-tap division. Consecutive frame indices in each
group are exact integers in binary64 because their magnitudes are below
2^50 + 513. Subtract each index from the original position. There is no
accumulated phase. A negative zero distance and positive zero both select
the exact central coefficient 1.

Use fixed local arrays and safe Rust. The compiler can group independent
operations without CPU detection or target-specific instructions in source.
Visit frames and channels in the original order. Preserve all scalar
products, sums and the final scale. Use the existing loop for the tail.
Callers need no changes.

Windows trials showed little gain for two taps and slower results for
sixteen. Eight improved the long reads. Short reads varied, so retain
the scalar loop below 128 taps. Check every remainder, the cutoff, both
signs, position limits and rate neighbors against direct evaluation.
Revisit if the accepted domain, arithmetic, stack budget or performance
on supported targets changes.

[0004](0004-stereo-cutoff.md) supersedes the 128-tap cutoff.
