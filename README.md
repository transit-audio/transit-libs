# Transit Libraries

Portable Rust libraries developed for [Transit](https://github.com/transit-audio/transit).
Each library should work in a project that has no DAW, audio engine, UI, or Transit session model.

## First library

[transit-math](crates/math/README.md) is in preparation. The implementation still lives
[in Transit](https://github.com/transit-audio/transit/tree/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math).
This repository has no installable crate yet.

The first import will bring over the numerical tests, reference generators and benchmarks
with the code. See the [import checklist](docs/math-import.md) for compatibility criteria.

See [Contributing](CONTRIBUTING.md) for the review and testing process.

## License

You may use this repository under either the [MIT license](LICENSE-MIT) or the
[Apache License, Version 2.0](LICENSE-APACHE), at your option.

SPDX license expression `MIT OR Apache-2.0`. Contributions submitted for inclusion are offered under the same terms.
