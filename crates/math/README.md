# transit-math

Planned standalone import of [Transit's portable math library](https://github.com/transit-audio/transit/tree/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math).
No package is available here yet.

The source provides `f32` and `f64` functions, conversion constants, gain and pan
conversions, and real and complex FFTs with caller-owned buffers.
It uses `no_std`, requires no heap, and forbids unsafe code in the crate.

The goal is reproducible results for identical inputs under the default IEEE floating-point
environment. Accuracy and bitwise reproducibility are separate properties.
The [import checklist](../../docs/math-import.md) describes how to verify both.

Read the [architecture decisions](docs/adr/README.md) for the numerical contracts,
their rationale and the original regression tests.
