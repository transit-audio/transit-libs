# Transit Libraries

Independent Rust libraries for [Transit](https://github.com/transit-audio/transit) and other applications.
Choose the capability you need. No application, project model or UI is required.

[Try a 24-bit audio example](#try-it) · [Browse the packages](#packages) · [See the dependency graph](#production-dependencies)

## Packages

All packages are pre-release. [Pin a tested revision](docs/adr/0013-pinned-adoption.md) for evaluation.

**In use** identifies a dependency in [Transit at 983b25a0](https://github.com/transit-audio/transit/blob/983b25a00510b71dab3ece0be66721328f59858f/Cargo.lock).
Transit may use an earlier revision. **Under qualification** means checks are
in progress. **Development** means available for evaluation. We reserve
**Stable** for formal adoption in Transit beta with a
[compatibility commitment](docs/adr/0003-releases.md).

| Domain | Package | Use it for | Status |
| --- | --- | --- | --- |
| [Math](crates/math/README.md) | [transit-math-portable](crates/math/portable/README.md) | Reproducible scalar functions and constants | In use indirectly |
| [Math](crates/math/README.md) | [transit-math-fft](crates/math/fft/README.md) | Real and complex transforms with caller-owned storage | Development |
| [Audio](crates/audio/README.md) | [transit-audio-gain](crates/audio/gain/README.md) | Amplitude ratios, decibels and stereo pan laws | Development |
| [Audio](crates/audio/README.md) | [transit-audio-pan](crates/audio/pan/README.md) | Stereo laws and speaker coefficients | Development |
| [Audio](crates/audio/README.md) | [transit-audio-peak](crates/audio/peak/README.md) | Finite sample peak in linear amplitude | Development |
| [Audio](crates/audio/README.md) | [transit-audio-file-aiff](crates/audio/file/aiff/README.md) | AIFF inspection, exact samples and fresh export | Under qualification |
| [Audio](crates/audio/README.md) | [transit-audio-delay](crates/audio/delay/README.md) | Single-channel integer and fractional delay taps | Under qualification |
| [Audio](crates/audio/README.md) | [transit-audio-file-flac](crates/audio/file/flac/README.md) | Native FLAC reading, verification and writing | Under qualification |
| [Audio](crates/audio/README.md) | [transit-audio-file-wav](crates/audio/file/wav/README.md) | WAVE inspection, encoded frame access and RIFF/RF64 export | Under qualification |
| [Audio](crates/audio/README.md) | [transit-audio-pcm](crates/audio/pcm/README.md) | Signed little-endian PCM conversion for normalized f32 samples | In use |
| [Audio](crates/audio/README.md) | [transit-audio-resample](crates/audio/resample/README.md) | Band-limited reads at fractional source positions | Development |
| [Audio](crates/audio/README.md) | [transit-audio-smoothing](crates/audio/smoothing/README.md) | Single-sample smoothing with caller-supplied decay | Development |
| [Audio](crates/audio/README.md) | [transit-audio-biquad](crates/audio/biquad/README.md) | Stateful f32 biquad processing with normalized coefficients | Development |
| [Audio](crates/audio/README.md) | [transit-audio-loudness](crates/audio/loudness/README.md) | Gated integrated loudness from K-weighted audio frames | In use |
| [MIDI](crates/midi/README.md) | [transit-midi-clock](crates/midi/clock/README.md) | Clock arrival cadence and loss | Under qualification |
| [MIDI](crates/midi/README.md) | [transit-midi-file](crates/midi/file/README.md) | Standard MIDI file reader and writer | Development |
| [MIDI](crates/midi/README.md) | [transit-midi-notes](crates/midi/notes/README.md) | Note names and parsing with explicit middle C | Development |
| [Realtime](crates/realtime/README.md) | [transit-realtime-publish](crates/realtime/publish/README.md) | Bounded snapshots and terminal results | Under qualification |
| [Time](crates/time/README.md) | [transit-time-rate-map](crates/time/rate-map/README.md) | Rendered spans and event crossings | Under qualification |
| [Time](crates/time/README.md) | [transit-time-device-clock](crates/time/device-clock/README.md) | Device frame and host timestamp conversion with fit diagnostics | Development |
| [Time](crates/time/README.md) | [transit-time-musical](crates/time/musical/README.md) | Exact signed tick and frame projections over prepared tempo changes | Development |
| [Time](crates/time/README.md) | [transit-time-timecode](crates/time/timecode/README.md) | Signed sample, frame and drop-frame label conversion | Development |

## Try it

### Turn down a stereo frame

With Rust 1.90 or later, create a small app. The command pins the PCM
library to a tested Git revision so you can try it before publication.

~~~sh
cargo new --bin pcm-demo
cd pcm-demo
cargo add transit-audio-pcm --git https://github.com/transit-audio/transit-libs.git --rev 5b972e82f5207ded9df7bb5df7be247c6bceb247
~~~

Replace `src/main.rs` with this example. Each channel occupies three
little-endian bytes. The loop halves the amplitude in place.

~~~rust
use transit_audio_pcm::{decode_i24_le, encode_i24_le};

fn main() {
    let mut frame = [[0, 0, 0x40], [0, 0, 0xc0]]; // Left +0.5, right -0.5
    for sample in &mut frame {
        *sample = encode_i24_le(decode_i24_le(*sample) * 0.5);
    }
    println!("{:?}", frame.map(decode_i24_le));
}
~~~

Run `cargo run --locked`. You should see `[0.25, -0.25]`.

### More examples

Each package README starts with a Rust snippet. Use the package name
from the table in the same `cargo add` command and put the snippet
inside `fn main()`.

- [Transform a signal and recover it with an inverse FFT](crates/math/fft/README.md)
- [Parse a MIDI note with an explicit middle C](crates/midi/notes/README.md)
- [Find the first frame of a tempo change](crates/time/musical/README.md)
- [Handle a gap in device timestamps](crates/time/device-clock/README.md)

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
        n2["transit-audio-delay"]
        n3["transit-audio-file-wav"]
        n4["transit-audio-pcm"]
        n5["transit-audio-peak"]
        n6["transit-audio-smoothing"]
        n7["transit-math-portable"]
        n8["transit-midi-clock"]
        n9["transit-midi-file"]
        n10["transit-midi-notes"]
        n11["transit-realtime-publish"]
        n12["transit-time-device-clock"]
        n13["transit-time-musical"]
        n14["transit-time-rate-map"]
        n15["transit-time-timecode"]
    end
    subgraph tier1["Tier 1"]
        n16["transit-audio-file-aiff"]
        n17["transit-audio-file-flac"]
        n18["transit-audio-gain"]
        n19["transit-audio-loudness"]
        n20["transit-audio-pan"]
        n21["transit-audio-resample"]
        n22["transit-math-fft"]
    end
    n0 --> n7
    n4 --> n16
    n4 --> n17
    n7 --> n18
    n7 --> n19
    n7 --> n20
    n7 --> n21
    n7 --> n22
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

## Future audio work

[Spatial panning over speaker layouts including height and binaural rendering
with head-related transfer functions](crates/audio/pan/docs/adr/0002-calibration.md#spatial-work-reserved-for-later)
are planned for monitoring and explicit export.

## License

Choose the [MIT license](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE).
Contributions use the same terms (`MIT OR Apache-2.0`). See [NOTICE](NOTICE) and [source credits](ATTRIBUTION.md).
