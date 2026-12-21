# 0018 · Caller resource policy

Supersede admission limits in [0016](0016-musical-time.md) and
[0017](0017-fractional-time.md). A long recording can exceed a tested
map size. Raising a fixed ceiling moves the refusal to another session.
The consumer decides what cost is acceptable and whether to simplify.
Libraries report cost and optimize it. Numerical domains still apply.

Adopt the [package decision](../../crates/time/musical/docs/adr/0003-resources.md).
No new dependency, clock policy or change to reads. Existing callers
should choose allowances before upgrading if they relied on implicit
limits. Reopen on a new resource model or evidence of unreported work.

[Explicit policy](0019-explicit-policy.md) supersedes optional allowances and implicit unlimited work.
