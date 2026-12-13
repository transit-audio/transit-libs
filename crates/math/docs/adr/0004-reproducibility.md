# 0004 · Reproducibility and accuracy

**Approved.** Shared requirements carried forward from [0001](0001-portable-arithmetic.md).

Equal errors can hide different result bits. Identical bits can reproduce a bug.
Apply the [repository contract](../../../../docs/architecture/numerics.md) and
keep two independent checks. Use common pinned hashes with canonical NaNs for
reproducibility and higher-precision references with stated metrics for accuracy.
Record generator versions, input construction and rounding order. Compare
regenerated fixtures byte for byte. Preserve scalar evaluation order even where
SIMD reduction trees would improve throughput. Reopen before changing the
floating-point environment, reference method or equivalence criteria.
