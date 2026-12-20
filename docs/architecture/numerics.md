# Numerical compatibility across domains

For identical input bits, initial state, operation sequence and compatible versions
on qualified IEEE binary32/binary64 targets, require identical non-NaN result bits
across CPUs, profiles and features. Include signed zeros, infinities and subnormals.
Compare NaNs by classification unless a function specifies a particular result.
The caller supplies round-to-nearest, ties-to-even and gradual underflow.
Never change caller floating-point controls.

Use portable primitives for platform-sensitive functions. Native basic arithmetic
must preserve ordering. Forbid fast math, reassociation and implicit contraction.
Fuse only explicitly specified operations. Audit build-time tables and generated
code too. SIMD belongs with the accelerated algorithm. Compare every dispatch path
with scalar results on hardware, including exceptional lanes, tails and unaligned data.

## Evidence before release

Run the [native DSP comparison](../../tools/verification/README.md) to
localize cross-target differences before reviewing package-specific results.

- Execute shared bit fixtures in debug and release on Windows x86-64 MSVC,
  Linux x86-64 GNU and macOS ARM64. Compile libraries for
  `thumbv7em-none-eabihf` separately. Record execution gaps. Extend qualification
  to Linux ARM64, 32-bit, WebAssembly and baseline versus accelerated builds
  before claiming those configurations. Check Rust 1.90 and stable.
- Pair bit tests with independent high-precision references. State the input set,
  metric and bound. Test edge cases, identities and errors. Never introduce
  platform-specific pins. Investigate changed bits before revising fixtures,
  including apparent accuracy improvements.
- Compare medians of at least five release runs on the same host with the
  baseline. Record CPU, OS, compiler, flags, features, input sizes and distribution.
  Investigate regressions without weakening correctness. Timing is benchmark evidence.
- Document any compatibility change in the owning ADR and release notes with
  affected consumers, before/after results and migration instructions.
