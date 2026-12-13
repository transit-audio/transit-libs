# Transit Libraries

Independent Rust libraries originating in [Transit](https://github.com/transit-audio/transit).
Choose the capability you need. No application, project model or UI is required.

| Domain | Package | Use it for |
| --- | --- | --- |
| [Math](crates/math/README.md) | `transit-math-portable` | Reproducible scalar functions and constants |
| Math | `transit-math-fft` | Real and complex transforms with caller-owned storage |
| [Audio](crates/audio/README.md) | `transit-audio-gain` | Amplitude ratios, decibels and stereo pan laws |

Each package starts at 0.1.0 and evolves independently. The initial extraction targets
Rust 1.90 and edition 2024. Publication is pending separate approval.

Read the [numerical contract](docs/architecture/numerics.md), [migration map](docs/migrations/transit-math.md)
and [contribution guide](CONTRIBUTING.md).

## License

Choose the [MIT license](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE).
Contributions use the same terms (`MIT OR Apache-2.0`). See [NOTICE](NOTICE).
