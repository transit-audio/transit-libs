# Math domain

Apply the [numerical standard](../../docs/architecture/numerics.md) to every
scalar and optimized path. Keep both libraries unconditionally `no_std`,
allocation-free and `#![forbid(unsafe_code)]`. Keep domain-specific conversions
outside math. Require both exact regression fixtures and independent accuracy
evidence. Review [domain decisions](docs/adr/README.md) before changing either.
