# 0002 · Exact table strides

At rate 32 the [original algorithm](0001-reader.md) visits up to 1,024
taps. Recomputing the scaled distance, index and fraction for each tap
costs more than walking fixed indices. Preserve the original tap set, order,
products, sums and final scale. No storage or caller changes are needed.

Let m = max(1, rate). When m is an exact power of two and the magnitude
of the position is at least 16m, use an integer stride of 512/m. Compute
the first coefficient on each side separately. The proof in the reader
relies on exact subtraction, power-of-two scaling and the position bound.
Keep per-tap division for all other rates and for positions near zero.
Replacing division by reciprocal multiplication or advancing a floating
phase can change rounded interpolation fractions. Skipping zero taps can
change results for nonfinite samples and observable source access.

For two active channels use two local f32 accumulators, reading left then
right at each tap. This avoids a runtime channel loop and repeated output
writes. All other channel counts use the same coefficient traversal with
the generic loop. An initial stride-only benchmark slowed half-rate stereo
from 136 to 150 ns per frame. The stereo variant measured 120 ns against
148 ns for its paired baseline on the same Windows host.

The range check in `taps` already ensures that each scaled distance lies
in [0, 16). Split the coordinate once using an i32 index in [0, 8192)
before converting to usize. Public coefficient lookups still validate
their input. No sample or coefficient is discarded.

Test the boundary on both signs, adjacent floating-point rates and each
eligible stride against the literal loop. Compare stereo timings with the
previous implementation and rerun the allocation, streaming and frequency
checks. Reopen for changes to the phase count, support, input bounds or
rounding rules, or if the optimization regresses common rates.
