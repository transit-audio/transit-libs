# First import checklist

Source snapshot [95fdb46a](https://github.com/transit-audio/transit/tree/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math).
Check for subsequent changes before import. Keep the original in Transit during validation.

## Package

- [ ] Create a Rust 2024 workspace with resolver 3, Rust 1.90 baseline and license
  `MIT OR Apache-2.0`. Put `transit-math` in `crates/math`. Include both license
  texts and relevant notices in the package. Verify the source notices before moving code.
- [ ] Import src, tests, reference data and generators, and both benchmark examples.
  Record source hashes and any path or harness changes. Preserve the public modules,
  constants and numerical behavior. Document the current gain caps and pan conventions.
- [ ] Preserve `libm = "=0.2.16"` with upstream defaults. Keep rustfft test-only.
  Replace the transit-rt allocation counter with an independent test probe that
  also checks deallocations. Keep the production dependency tree minimal.
- [ ] Run formatting, Clippy with warnings denied, rustdoc, tests and packaging.
  Build a small external consumer of the unpacked package without workspace patches,
  flags or path dependencies. Inspect the normal dependency tree and feature resolution.

## Numerical acceptance

- [ ] Compare the original and imported outputs on identical inputs. Keep one set of
  scalar and FFT pins across Windows x86-64 MSVC, Linux x86-64 and macOS ARM64.
  Run debug and release. Compile for thumbv7em-none-eabihf. Track runtime coverage separately.
- [ ] Preserve per-function ULP bounds on the reference sets, identities, nonfinite
  cases, signed zeros, subnormals, gain and pan grids, adversarial midpoints and
  monotonicity. Run the exhaustive release near-tie survey separately.
- [ ] Verify real and complex transforms in both directions and precisions at every
  supported power of two from 256 through 524288. Check the independent DFT,
  round trips, inverse scaling, invalid buffers and zero allocations.
- [ ] Compare release benchmarks against the source on the same host. Record the
  results, limitations and reproducible commands in the crate documentation.

Keep changes to FFT size support, mixer-specific API design, versioning, publication
and any future Transit dependency switch separate from numerical parity work.
