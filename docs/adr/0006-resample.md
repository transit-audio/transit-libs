# 0006 · Fractional audio reads

Extends [0002](0002-dependencies.md) with one edge from
`transit-audio-resample` to `transit-math-portable`. A slice reader for
offline sample-rate conversion and a streaming reader need the same filter.
The [Transit source](https://github.com/transit-audio/transit/tree/bb7ccf56619dc34f5ad1c6dfa6c91591b1712aed/crates/resample)
already separates position and rate from transport and clip mapping.

Keep those callers independent. Use portable sine, square root, floor and
ceiling with the existing libm pin and features. No new production backend,
optional feature or build dependency. Reuse stats_alloc 0.1.10 under MIT for test instrumentation only. A Transit runtime dependency
would couple verification to the application.

Follow the [audio decision](../../crates/audio/docs/adr/0001-reader.md).
Replace the aggregate math import and adapt the allocation probe. Verify a
version-only consumer and the inherited tests before adoption. Reopen if
the consumer needs buffering policy or the dependency graph changes.
