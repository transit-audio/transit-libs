# Extraction checklist

Use the [baseline and API map](migrations/transit-math.md) and
[extraction decision](adr/0005-extraction.md). Check off only observed results. See the [Windows verification record](migrations/windows-verification.md).

- [x] Verify source tree, file hashes, notices and licenses. Capture mechanically
  outside packages. Preserve tests, generators, benchmarks and golden vectors.
- [x] Extract portable, FFT and gain separately. Record path, import and harness
  changes. Retain default features of exactly pinned libm 0.2.16.
- [x] Regenerate each reference set independently and compare bytes and SHA-256
  with the original. Compare original and extracted outputs on identical inputs.
- [x] Run the [root checks](../AGENTS.md), [target matrix and benchmarks](architecture/numerics.md)
  and [external consumer verification](adr/0004-verification.md) for each package.
  Record commands, target features, observed results and gaps.
- [x] Check scalar pins, ULP ceilings, identities, signed zeros, nonfinite inputs
  and subnormals. Check pan and gain grids, monotonicity and adversarial midpoints.
  Run the exhaustive near-tie survey separately in release.
- [x] Check all 96 FFT combinations, DFT references, round trips, scaling, errors
  and allocation/deallocation counts. Keep 64 and 128 outside this qualification.
- [x] Remove the temporary capture after numerical parity and recheck the archives.
  Preserve the [baseline in Git history](migrations/transit-math.md).
- [x] [Compare the capture with Transit main on 2026-12-15](migrations/2026-12-15.md).
- [ ] Repeat the comparison at cutover and verify downstream parity against released or
  [pinned](adr/0013-pinned-adoption.md) packages.
  Publication and adoption remain separate decisions.
