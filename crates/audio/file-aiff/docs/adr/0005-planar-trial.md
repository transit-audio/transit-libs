# 0005 Signed planar measurement trial

Research only, outside the shipping surface. The refill consumer requires
binary32 planes in file order. Compare a checked destination inside the
reader with raw interleaved decode followed by conversion. An unchecked
span would move padding, limits and partial-frame handling into the caller.

Keep [the original contract](0001-contract.md) and raw path unchanged.
For accepted signed input use the significant signed code divided by two
to the power of significant width minus one, rounded once to nearest
binary32 with ties to even. Preserve positive zero without saturation.
Reject unsupported destinations before touching state. Match raw progress
and charges even on failure. No new allocation or dependencies.

The isolated author and independent test author received the same reviewed
profile 9eb1684481244063aad55060dd0c9ad6501f15164212100a868e79489ed4e6ed.
Their logged commands were checked against permitted inputs before integration.
The experiment duplicates some cursor handling. Do not migrate callers or
merge this binding. Reconsider only after bit, accounting, neighboring cost
and sustained refill qualification, independent review and API approval.

## Measurement protocol

Run the full-size correctness control before any performance run.

~~~sh
cargo test --release --locked -p transit-audio-file-aiff --test pins -- planar_cost::full_size_planar_controls --exact --ignored
~~~

On a quiet host select only `planar_cost::timings` with the same command
and add `--nocapture --test-threads=1` after the test filter. Record the
compiler, host, load and affinity. Keep three or more independent processes.
The six trials cover all orders of direct conversion, raw decode followed
by conversion and an identical raw control. Check the duplicate first.
Report each block size, depth, byte order, channel count, delivery shape
and inspection mode separately. Divide nanoseconds by channel samples.
Preserve raw observations alongside minimum, median and quartiles.

The caller forms plane references inside each measured window. These
measurements cannot isolate the difference from a flat strided destination.
Neither file I/O nor ring writes are included. This comparison alone
cannot qualify the unchanged raw paths against the shipping build.

## Interpretation and exit criteria

Use 65,536 frames for the refill claim. Single 4,096-frame calls are
preview diagnostics subject to timer resolution. The intermediate buffer
is warm, which can favor the control. For big-endian 24-bit data the
control uses a bulk routine and the trial processes one frame at a time.
Report that difference beside the result. A slower trial rules out only
this implementation. It does not establish a lower bound for direct
conversion.

If sustained results warrant a production proposal, require one common
reader loop for window accounting, retries, partial frames, validation
and commit. Select the destination outside the inner loop where practical.
Requalify unchanged raw paths independently. The duplicate loop and
ungated experimental method must never ship as written.

The capacity product check is defensive. Disjoint, valid, nonempty
binary32 planes would exhaust the target address space before their
combined element count could overflow usize. Do not construct invalid
slices to test the guard.
