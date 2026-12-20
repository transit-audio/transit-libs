# Transit Libraries

Independent Rust libraries for [Transit](https://github.com/transit-audio/transit) and other applications.
Choose the capability you need. No application, project model or UI is required.

| Domain | Package | Use it for |
| --- | --- | --- |
| [Math](crates/math/README.md) | `transit-math-portable` | Reproducible scalar functions and constants |
| Math | `transit-math-fft` | Real and complex transforms with caller-owned storage |
| [Audio](crates/audio/README.md) | `transit-audio-gain` | Amplitude ratios, decibels and stereo pan laws |
| Audio | [transit-audio-resample](crates/audio/resample/README.md) | Band-limited reads at fractional source positions |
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
        n1["transit-math-portable"]
        n2["transit-time-timecode"]
    end
    subgraph tier1["Tier 1"]
        n3["transit-audio-gain"]
        n4["transit-audio-resample"]
        n5["transit-math-fft"]
    end
    n0 --> n1
    n1 --> n3
    n1 --> n4
    n1 --> n5
~~~
<!-- dependencies:end -->

[Full graph including build and test dependencies](docs/architecture/dependencies.md)
· [JSON](docs/architecture/dependencies.json)

## Compatibility

Each package starts at 0.1.0 and evolves independently. The initial extraction targets
Rust 1.90 and edition 2024. Publication is pending separate approval.

Read the [numerical contract](docs/architecture/numerics.md), [migration map](docs/migrations/transit-math.md)
and [contribution guide](CONTRIBUTING.md). See the [release checklist](docs/release-readiness.md)
and [extraction review](docs/architecture/extraction-review.md) for follow-up work.

## License

Choose the [MIT license](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE).
Contributions use the same terms (`MIT OR Apache-2.0`). See [NOTICE](NOTICE) and [source credits](ATTRIBUTION.md).
