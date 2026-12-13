# Math

This domain contains two independent packages. Use
`transit_math_portable::{f32, f64, consts}` for deterministic primitives.
Use `transit_math_fft` for real and complex transforms. Only FFT depends on
portable. Neither exposes [audio conversions](../audio/README.md).

See the [decisions](docs/adr/README.md) and [API migration map](../../docs/migrations/transit-math.md).
