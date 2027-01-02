# Source credits

Transit Libraries maintains these packages under MIT OR Apache-2.0.
The [project notice](NOTICE) covers original work. Each package includes
[MIT](LICENSE-MIT) and [Apache 2.0](LICENSE-APACHE) license texts.

## Independent work

[Timecode](crates/time/timecode/README.md) was implemented directly from the
[boundary contract](crates/time/timecode/docs/adr/0001-boundaries.md).
The implementation and test suite were written separately. No application
code, fixtures or external dependencies are included in that package.

[Smoothing](crates/audio/smoothing/README.md),
[biquad](crates/audio/biquad/README.md) and [integrated loudness](crates/audio/loudness/README.md)
have independent implementations and separately written tests based on
[behavioral contracts](docs/adr/0010-audio-primitives.md). No source or
fixtures were imported. Loudness uses portable math and its libm dependency.

[PCM](crates/audio/pcm/README.md) implements the [sample contract](crates/audio/pcm/docs/adr/0001-contract.md)
with new arithmetic tests and no dependencies. The [consumer review](docs/architecture/pcm-review.md)
identifies the adapter history. No adapter code or stored cpal data ships here.

[MIDI note text](crates/midi/notes/README.md) and [sample peak](crates/audio/peak/README.md)
were written from documented behavior. The [review](docs/architecture/primitive-review.md)
records the consumer origins and parity checks. Neither includes application
source, external dependencies, instrument tables or imported tests.

## Source history

The [math snapshot](https://github.com/transit-audio/transit/tree/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math)
and [reader snapshot](https://github.com/transit-audio/transit/tree/bb7ccf56619dc34f5ad1c6dfa6c91591b1712aed/crates/resample)
identify the Transit inputs. File hashes and migration records
are in [math](docs/migrations/source.json) and [reader](docs/migrations/resample.json).

| Package | Source and changes |
| --- | --- |
| [Portable](crates/math/portable/README.md) | Transit math wrappers, integer powers, constants and reference generation. The backend is a Cargo dependency on [libm 0.2.16](https://crates.io/crates/libm/0.2.16) under MIT. Its sources and embedded notices remain with that dependency. |
| [Gain](crates/audio/gain/README.md) | Transit Libraries independently implemented gain and pan conversions, grid tests and benchmarks against the Transit numerical contract. The reference tables come from Transit math. |
| [FFT](crates/math/fft/README.md) | The transform comes from Transit math. Transit Libraries independently implemented the test input generator to reproduce the pinned sequences. |
| [Reader](crates/audio/resample/README.md) | Transit introduced the fractional reader in [2ea1244f](https://github.com/transit-audio/transit/commit/2ea1244fdf6b70fe81c86fd1a4716e86715e127b). The package adapts the Transit reader, tests and examples, including subsequent changes to tap evaluation and stereo layouts. |

[Musical time](crates/time/musical/README.md) was developed here from the
[conversion contract](crates/time/musical/docs/adr/0001-contract.md) and
[local experiment](tools/tempo-study/probe.rs). The
[study](docs/architecture/tempo-preparation.md) cites conceptual precedents.
No DAW or third-party implementation was imported.

[Device clock](crates/time/device-clock/README.md) was independently
implemented from the [measurement contract](crates/time/device-clock/docs/adr/0001-contract.md).
The compatibility baseline is [Transit e55aa592](https://github.com/transit-audio/transit/tree/e55aa59239922aa266e525bff02ae33d9a890671/crates/playback/src/device_clock.rs).
The package tests use original synthetic observations. Application replay
files are separate qualification inputs and are excluded from the archive.

[Sample history](crates/audio/delay/README.md) uses independently authored Rust and synthetic tests. See its [source record](crates/audio/delay/docs/adr/0001-contract.md).

[Realtime publication](crates/realtime/publish/README.md) uses independent Rust and synthetic schedules. See its [source record](crates/realtime/publish/docs/adr/0001-contract.md).

[Native FLAC](crates/audio/file/flac/README.md) uses independently
authored Rust and synthetic tests based on the
[reader contract](crates/audio/file/flac/docs/adr/0001-contract.md).
See [access and verification](crates/audio/file/flac/docs/adr/0002-access.md)
for the private audio checksum and independent conformance checks.

[WAVE inspection](crates/audio/file/wav/README.md) uses independently
authored Rust and synthetic tests. Its [source record](crates/audio/file/wav/docs/adr/0001-contract.md)
identifies the field references and the separation between implementation
and qualification.

[AIFF interchange](crates/audio/file/aiff/README.md) uses independently
authored Rust and synthetic fixtures. The [source record](crates/audio/file/aiff/docs/adr/0001-contract.md)
describes the specification inputs, separate author sessions and audit limits.

[MIDI Clock](crates/midi/clock/README.md) uses an independently authored ordinal fit and an all-pairs test reference.

[Rendered crossings](crates/time/rate-map/README.md) are independently implemented from a frame ownership contract.

[Speaker coefficients](crates/audio/pan/README.md) were independently
implemented from the pan equations, a consumer survey of layout order and
observed behavior, and the WAVE and ITU references in the
[contract](crates/audio/pan/docs/adr/0001-contract.md). No application
implementation was imported. The [reference generator](tools/verification/pan/generate.py)
derives the test words from the mathematical definitions. A separate
high-precision calculation confirmed all 597 exact-center pairs.
