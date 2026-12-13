# Extraction checklist

Use the [baseline and API map](migrations/transit-math.md) and
[extraction decision](adr/0005-extraction.md). Check off only observed results.

- [ ] Verify source tree, file hashes, notices and licenses. Capture mechanically
  outside packages. Preserve tests, generators, benchmarks and golden vectors.
- [ ] Extract portable, FFT and gain separately. Record path, import and harness
  changes. Retain default features of exactly pinned libm 0.2.16.
- [ ] Regenerate each reference set independently and compare bytes and SHA-256
  with the original. Compare original and extracted outputs on identical inputs.
- [ ] Run the [root checks](../AGENTS.md), [target matrix and benchmarks](architecture/numerics.md)
  and [external consumer verification](adr/0004-verification.md) for each package.
  Record commands, target features, observed results and gaps.
- [ ] Check scalar pins, ULP ceilings, identities, signed zeros, nonfinite inputs
  and subnormals. Check pan and gain grids, monotonicity and adversarial midpoints.
  Run the exhaustive near-tie survey separately in release.
- [ ] Check all 96 FFT combinations, DFT references, round trips, scaling, errors
  and allocation/deallocation counts. Keep 64 and 128 outside this qualification.
- [ ] Remove temporary capture after parity. Verify archive contents again.
  Reconcile upstream before adoption. Publication and adoption remain separate decisions.
