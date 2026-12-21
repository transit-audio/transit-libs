# Transit Libraries

Independent Rust libraries for [Transit](https://github.com/transit-audio/transit) and other applications.
Choose the capability you need. No application, project model or UI is required.

| Domain | Package | Use it for |
| --- | --- | --- |
| [Math](crates/math/README.md) | [transit-math-portable](crates/math/portable/README.md) | Reproducible scalar functions and constants |
| [Math](crates/math/README.md) | [transit-math-fft](crates/math/fft/README.md) | Real and complex transforms with caller-owned storage |
| [Audio](crates/audio/README.md) | [transit-audio-gain](crates/audio/gain/README.md) | Amplitude ratios, decibels and stereo pan laws |
| [Audio](crates/audio/README.md) | [transit-audio-peak](crates/audio/peak/README.md) | Finite sample peak in linear amplitude |
| [Audio](crates/audio/README.md) | [transit-audio-pcm](crates/audio/pcm/README.md) | Signed little-endian PCM conversion for normalized f32 samples |
| [Audio](crates/audio/README.md) | [transit-audio-resample](crates/audio/resample/README.md) | Band-limited reads at fractional source positions |
| [Audio](crates/audio/README.md) | [transit-audio-smoothing](crates/audio/smoothing/README.md) | Single-sample smoothing with caller-supplied decay |
| [Audio](crates/audio/README.md) | [transit-audio-biquad](crates/audio/biquad/README.md) | Stateful f32 biquad processing with normalized coefficients |
| [Audio](crates/audio/README.md) | [transit-audio-loudness](crates/audio/loudness/README.md) | Gated integrated loudness from K-weighted audio frames |
| [MIDI](crates/midi/README.md) | [transit-midi-notes](crates/midi/notes/README.md) | Note names and parsing with explicit middle C |
| [Time](crates/time/README.md) | [transit-time-device-clock](crates/time/device-clock/README.md) | Device frame and host timestamp conversion with fit diagnostics |
| [Time](crates/time/README.md) | [transit-time-musical](crates/time/musical/README.md) | Exact signed tick and frame projections over prepared tempo changes |
| [Time](crates/time/README.md) | [transit-time-timecode](crates/time/timecode/README.md) | Signed sample, frame and drop-frame label conversion |

## Production dependencies

Read left to right from dependencies to the crates that use them.

<!-- dependencies:start -->
~~~mermaid
flowchart LR
    subgraph external["External"]
        n0(["libm 0.2.16"])
    end
    subgraph tier0["Tier 0"]
        n1["transit-audio-biquad"]
        n2["transit-audio-pcm"]
        n3["transit-audio-peak"]
        n4["transit-audio-smoothing"]
        n5["transit-math-portable"]
        n6["transit-midi-notes"]
        n7["transit-time-device-clock"]
        n8["transit-time-musical"]
        n9["transit-time-timecode"]
    end
    subgraph tier1["Tier 1"]
        n10["transit-audio-gain"]
        n11["transit-audio-loudness"]
        n12["transit-audio-resample"]
        n13["transit-math-fft"]
    end
    n0 --> n5
    n5 --> n10
    n5 --> n11
    n5 --> n12
    n5 --> n13
~~~
<!-- dependencies:end -->

[Full graph including build and test dependencies](docs/architecture/dependencies.md)
· [JSON](docs/architecture/dependencies.json)

## Compatibility

Each package starts at 0.1.0 and evolves independently. The initial extraction targets
Rust 1.90 and edition 2024. Publication is pending separate approval.

Read the [numerical contract](docs/architecture/numerics.md), [migration map](docs/migrations/transit-math.md)
and [contribution guide](CONTRIBUTING.md). The [engineering guidance](docs/architecture/engineering-guidance.md)
explains how to design and qualify a capability. See the [release checklist](docs/release-readiness.md)
and [extraction review](docs/architecture/extraction-review.md) for follow-up work.

## License

Choose the [MIT license](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE).
Contributions use the same terms (`MIT OR Apache-2.0`). See [NOTICE](NOTICE) and [source credits](ATTRIBUTION.md).
