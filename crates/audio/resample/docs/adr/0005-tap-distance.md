# 0005 · Shared fractional distance

Trimming the candidate range and looking up the coefficient must agree
at the open edge of the kernel. Separate formulas can drift and turn
a valid range into an out-of-bounds index. Use one inline function for
both ends, every eight-lane group and the scalar tail. Pass the original
position, the exact binary64 frame index and the scale `max(1, q)`.

Keep the subtraction, magnitude and division in that order. Division by
one is exact. The absolute value maps a negative zero distance to positive
zero. Either sign passes the support test and selects the central value
one. Keep the [exact stride](0002-strides.md) and its separate proof.
Avoid reciprocal multiplication or incremental positions, which can
round differently. The [grouping decision](0004-stereo-cutoff.md) stands.

No migration or new storage is required. Compare negative zero against
literal evaluation and check both input layouts against the previous
reader on an idle host. Reopen if the compiler stops grouping divisions,
the supported range changes or a repeatable slowdown appears.
