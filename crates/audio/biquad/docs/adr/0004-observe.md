# 0004 · Observe state cleanup on request

Extend [0001](0001-contract.md). A zero output alone cannot distinguish
silence from a reset. Observe the existing recurrence once in a separate
in-place block operation. Reuse its cleanup and keep reports local.
Persistent counters would impose work and overflow policy on scalar and
planar calls. Existing callers need no change.

Count at most once per category per frame. Nonfinite input takes precedence.
For finite input, count a nonfinite output or either nonfinite candidate
memory as arithmetic failure. Count a nonzero finite memory of magnitude
at most 1e-25 removed on a finite output as a tiny flush. Both categories
can apply to distinct memories. A full reset is never a tiny flush.
Zeros of either sign are not flushes. No extra allocation or state.
Test partitions, simultaneous events, boundaries and subsequent tails.
Reopen if a consumer needs event locations or different cleanup.
