# 0003 · Compatibility and releases

Lockstep releases force unrelated upgrades. Each package owns its version,
starting at 0.1.0. Use patches for compatible fixes and bit-identical optimizations,
minor releases for additions. Changed guaranteed bits, rounding, normalization,
removed targets or incompatible APIs require a new compatibility line
(next minor before 1.0, next major thereafter). Document migration and review
dependent version ranges. Revisit if independent upgrades fail consumer tests.

Verify package contents, license texts, notices, numerical evidence and external
consumption before requesting approval. Publication requires explicit permission.
Verify portable from the registry before releasing either dependent package.
