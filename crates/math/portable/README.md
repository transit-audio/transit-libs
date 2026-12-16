# transit-math-portable

Reproducible single and double precision mathematical primitives without a heap.

The f32 and f64 modules provide trigonometry, logarithms, powers, rounding and explicit fused multiply-add. Integer powers use a fixed multiplication order. The consts module exposes rounded base conversion factors. Measured accuracy bounds apply to the reference sets in tests/accuracy.rs. NaN payloads and signs are unspecified.

~~~rust
use transit_math_portable::{f32, f64};

assert_eq!(f32::exp2(3.0), 8.0);
assert_eq!(f64::powi(2.0, -3), 0.125);
~~~

Requires Rust 1.90 or later. No standard library or heap is required in production. Use IEEE round-to-nearest with ties to even and gradual underflow.

Run `cargo test -p transit-math-portable` and `cargo bench -p transit-math-portable --bench portable` from the checkout. See [decisions](docs/adr/README.md) for compatibility details.

## Source and license

From [Transit math](https://github.com/transit-audio/transit/tree/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math).
Transit Libraries separated general math from audio conversions. The backend
is [libm 0.2.16](https://crates.io/crates/libm/0.2.16), an external MIT dependency.

MIT OR Apache-2.0. See the packaged `NOTICE` file.
