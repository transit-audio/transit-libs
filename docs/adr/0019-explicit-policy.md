# 0019 · Explicit resource choices

Supersedes the implicit unlimited entry points of [0018](0018-resource-policy.md).
A caller could previously admit quadratic work by omitting an argument.
Keep one entry per allocating or replaying operation in
[musical time](../../crates/time/musical/docs/adr/0004-policy.md).
Each allowance independently requires a ceiling or an explicit unlimited
choice. Require a separate stop choice. Report actual charges and retained
payload even when a request fails. No change to read contracts.

A single bounded flag cannot describe a memory ceiling with unlimited
work. A default ceiling would embed application policy. Work units are
local to a domain. Use the written convention and executable cases first.
Revisit sharing only with a second consumer and compatible versioning.
This breaks source compatibility. Keep existing consumers pinned until
they have migrated and repeated numerical and integration checks.
