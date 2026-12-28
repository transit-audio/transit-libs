# 0002 · Independent block append and snapshot reads

A producer can feed several destinations at different delays. Advancing
once per destination changes time. Keep one append separate from any
number of read-only historical snapshots. This extends [0001](0001-contract.md)
without imposing a block processor or changing individual taps.

For a newly appended block of B samples and nonnegative integer delay D
the consumer reads B samples ending at age D+1. Provision N >= D+B,
checking addition first. An append longer than capacity is valid but
a request to read it all back is rejected. Return InvalidAge for either
an invalid newest age or a range that extends beyond capacity. A valid
age is mandatory even for an empty destination. Read oldest to newest.
Return exact sample bits or reject without partial output.

The oldest-age experiment in [qualification](../qualification.md)
shows why a loop of individual taps cannot be recommended for block
compensation. Require independent chronological agreement, unchanged
single-sample behavior and no slowdown against an equivalent copying
history on every supported target before recommending adoption. Keep
a slower candidate separate. Revisit for a demonstrated need for aliasing,
additional storage or a different access pattern.

See the [independent qualification plan](../block-qualification.md).
