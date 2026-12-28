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
