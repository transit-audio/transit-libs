# 0001 · Portable arithmetic

**Status** · Inherited from [Transit 0055](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/docs/adr/0055-portable-math.md) §§1–2, 4–6 and
[Transit 0037](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/docs/adr/0037-adaptable-core-small-hardware.md) Tier B.

## Why

Platform transcendental functions can give different low bits for identical
inputs. A caller that enables a Cargo feature elsewhere in its dependency tree
should not change the results of an existing calculation.

## Decision

Keep `transit-math-portable` unconditionally `no_std`, allocation-free and
`#![forbid(unsafe_code)]`. The sole production dependency is
`libm = "=0.2.16"` with its default features. The exact manifest requirement
travels with the crate. A workspace lockfile alone cannot pin a consumer's build.

For identical argument bits, version, backend and operation sequence on supported
IEEE binary32/binary64 targets, require identical non-NaN result bits across
profiles and CPUs. This includes signed zeros, infinities and subnormals.
Compare NaN results by classification. Any function that maps a NaN input to a
defined finite value must return that value. The caller supplies round-to-nearest,
ties-to-even and gradual underflow. The library never adjusts thread controls.

- Expose free functions in `f32` and `f64`. Preserve the rounded literals in
  `consts`. Use the same backend with and without a standard library in the host.
- Compute `sin_cos` with separate sine and cosine calls. For `powi`, take the
  unsigned magnitude of the exponent, multiply selected squares from low bits
  to high bits, then take one reciprocal for a negative exponent. This covers
  `i32::MIN` without signed negation. Inverting the base first changes rounding.
- Keep explicit `mul_add` fused. Do not contract ordinary products and sums,
  reassociate expressions or enable fast math. A future SIMD path needs a
  decision and exact comparisons with the scalar path on each dispatch target.

## Alternatives and consequences

Platform math loses reproducibility. Vendoring the backend adds maintenance.
The exact pin can block a dependency upgrade. Resolve that conflict explicitly
and inspect the resolved features before considering a new pin.

## Verification and reopening

Run the same [bit tables](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/tests/tables.rs) on Windows x86-64 MSVC,
Linux x86-64 and macOS ARM64 in debug and release. Preserve FNV-1a pins with
canonicalized NaN outputs. Check [identities](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/tests/identities.rs)
and [accuracy](https://github.com/transit-audio/transit/blob/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math/tests/accuracy.rs) independently. Compare single precision
to higher precision and double precision to the generated reference data.
The measured worst errors in units of last place (ULPs) apply to the tested
sets. They are not a universal correct-rounding guarantee.

Compile for `thumbv7em-none-eabihf` and report that separately from execution.
Check an external consumer with its own lockfile. Verify that the resolved
`libm` features include the default `arch` feature. Review any additional
features enabled through Cargo feature unification. Add bit, accuracy and identity
tests for each new direct wrapper. Reopen for a backend, feature, arithmetic
or target change. Explain any changed bits, review the affected callers and
record benchmark results before revising shared fixtures or release notes.
Never keep different expected bits for different platforms.

Adapted from [math 0001](https://github.com/transit-audio/transit-libs/blob/7373ece8ccd88185cbdb39bb357e8b5dc3cccaa5/crates/math/docs/adr/0001-portable-arithmetic.md).
