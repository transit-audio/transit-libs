# Maintaining transit-math

- Treat output bits, supported domains, rounding and error bounds as public API.
  Keep signed zeros and subnormals. Check NaN classification independently of payload and sign.
  Preserve explicit special cases such as NaN gain inputs.
- Assume round-to-nearest, ties-to-even with gradual underflow. Never change a caller's
  floating-point control registers. Avoid platform transcendental functions, implicit
  contraction, reassociation and fast math. Preserve explicit fused operations where specified.
- Keep a single scalar reference. SIMD must match it bit for bit under the same contract,
  including tails, unaligned buffers and every supported dispatch path. Verify on real hardware.
- Keep production code safe, allocation-free and no_std. Pin libm exactly and review
  its resolved features. Keep comparison libraries and allocation probes test-only.
  No dependencies on application types, engines, UI or the Transit checkout.
- Compare performance with five release runs on the same machine and report medians,
  compiler, target features and input sizes. Investigate regressions without relaxing accuracy.
  Keep wall-clock assertions out of correctness tests.
- Run common bit fixtures and independent accuracy tests across supported targets.
  Never introduce target-specific pins or regenerate expected results to clear a failure.
  Record any changed bits and their cause. Verify downstream use outside the workspace.
- Write a decision in docs/adr/ before changing the backend, arithmetic order, rounding
  or NaN contract, FFT normalization or sizes, SIMD dispatch, allocation model, dependency
  policy or supported platforms. Include alternatives, compatibility impact, performance
  evidence, regression tests and the migration path. Keep the import behavior-preserving.
