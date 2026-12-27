# 0011 · Shared execution checks

The [SIMD study](../migrations/simd-feasibility.md) found timing differences
even when output bits matched. Enabling target features only permits code
generation. A passing build cannot demonstrate that a vector computation ran.

Extend [0004](0004-verification.md) with one platform-independent sequence
of named observations. Run it against public packages in separate native
baseline and feature builds. Require a development-only packed biquad
calculation on native x86-64 and AArch64. Compare outputs, both delay words
and an instruction-produced magnitude for every lane. Refuse missing hardware,
a missing execution record or a changed observation. Keep the existing
independent package tests. A common regression can pass a differential test.

Keep the probe in [verification tooling](../../tools/verification/README.md).
Isolate register and buffer access there. This avoids shipping instrumentation,
new dependencies or dispatch. Platform-specific pins would hide differences.
Disassembly alone would establish presence without execution. No published
API, production arithmetic, supported target or publication rule changes.
Run the tool alongside existing CI. Revisit for production dispatch, a new
architecture or a contract change. Every future production backend will
need its own execution evidence.

[0022](0022-macos-capacity.md) schedules both compiler runs before landing.
