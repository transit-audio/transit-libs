# 0002 · Planar channel blocks

Legacy EQ and dynamics can advance independent channel states at the
same frame. Successive frames of one filter and serial stages depend on
previous results. The [feasibility study](https://github.com/transit-audio/transit-libs/blob/c93cac5638ff6eb2ce878d11e4a26b661e1af127/docs/migrations/simd-feasibility.md)
favored groups of four in separate buffers. Stereo regressed on silence.

Add one optional operation to [0001](0001-contract.md). Pass one existing
filter per mutable channel slice, retaining each filter’s own coefficients
and memories. Require equal frame counts. Reject mismatched shapes before
writing any sample or state. Empty matching inputs succeed. Each lane
must match successive scalar calls, including swaps, cleanup and recovery.

Group four channels in a safe loop, leaving smaller tails to the existing
scalar path. Permit compiler vectorization without a CPU requirement.
Avoid a second state type, transposition buffers, a dependency and runtime
ISA detection. Temporary storage is constant. No allocation or locking.
Callers may alternate APIs at any block boundary. Existing consumers
need no migration. Keep processor policy and routing outside the library.

The [native measurements](https://github.com/transit-audio/transit-libs/actions/runs/50644917629)
showed higher silent-block costs on Apple ARM64. Skip a group only when
its state is clear and all input words are positive zero. With finite
coefficients, multiplication produces signed zero. Adding the cleared
first memory yields positive zero and cleanup clears both new memories.
Skipping solely on input silence would discard tails. A numerical zero
test on samples could leave negative zero in the output.

Compare complete sequences and final states with the scalar API on
native targets, including short blocks, unmatched shapes and exceptions.
Measure full call cost. Reopen if layout conversion or short-block costs
erase the benefit. No application adoption follows from this decision.
