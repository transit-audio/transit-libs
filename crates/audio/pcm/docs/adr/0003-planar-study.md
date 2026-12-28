# 0003 · Measure encoded input to planar binary32

Research only. The existing single-sample contract stays in force.
Measure the cost of writing and revisiting an interleaved sample array
before a consumer obtains separate channels. Compare with direct
conversion of resident whole frames. Use only fixed signed widths
and binary32 or binary64 input. Keep source evidence, partial frames,
resource checks and layout validation in the reader. A direct timing
cannot replace an end-to-end measurement with those checks.

The intermediate path uses exact sample words and the same conversion
as the direct path. Where the AIFF reader supports a representation,
also measure its actual read and conversion. Use deterministic finite
float inputs including negative zero, and compare every output bit.
No new guarantee for NaNs, clipping or overflow. No public interface,
dependency, dispatch, caller migration or production change. Revisit
only with independent numerical qualification and measured consumer
benefit for a supported layout.

## Consumer refill extension

Time a real WAVE selection and cursor feeding the same stereo conversion
at 64, 2,048, 4,096 and 65,536 frames. Compare resident conversion alone,
a complete window, a split inside a frame and both window shapes with
fresh inspection. Include selection, layout checks, cursor creation,
accounting, frame checks, delivery and conversion in the inspected paths.
Keep file construction and allocation outside the timer. A split retains
both the staged frame and the borrowed suffix. Check every output bit,
consumption and frame count. These are synthetic warm-memory measurements.
The 2.8 ns per channel sample target applies to a stereo 65,536-frame
refill on each target. Revisit if any measured encoding misses the target.
There is no production dependency, API or extraction decision.
