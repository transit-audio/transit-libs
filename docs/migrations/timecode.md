# Sample and timecode conversion review

[ADR 0009](../adr/0009-timecode.md) defines the independent library.
The application behavior below is comparison evidence. The package follows
the [signed boundary contract](../../crates/time/timecode/docs/adr/0001-boundaries.md).

## Consumers

Reviewed [Transit at 0882a216](https://github.com/transit-audio/transit/tree/0882a216e6e557b2d5e6e3617cd5d9bbb967024c/crates/time)
without building or modifying it. Two independent operations need the
same physical conversion.

| Caller | Shared calculation | Keep with the caller |
| --- | --- | --- |
| [Timeline display and text entry](https://github.com/transit-audio/transit/blob/0882a216e6e557b2d5e6e3617cd5d9bbb967024c/crates/time/src/format.rs) and [session alignment](https://github.com/transit-audio/transit/blob/0882a216e6e557b2d5e6e3617cd5d9bbb967024c/crates/engine/src/cmd/setup_more.rs#L392-L401) | Convert signed samples to a frame label and back | Parsing, formatting, selection, session offsets and pre-count zones |
| [MIDI Machine Control Locate](https://github.com/transit-audio/transit/blob/0882a216e6e557b2d5e6e3617cd5d9bbb967024c/crates/ui-studio/src/midi_transport.rs#L136-L157) | Validate the label and convert it to samples | Packet decoding, 23-hour limit, subframes, session offset and clamping to zero |

Keep tempo, grid snapping, feet and frames, serde, thiserror and the session
model in Transit. The conversion needs no audio buffer, resampler, floating
point backend or external package.

## Frame boundaries

Use the [source's 15 rates](https://github.com/transit-audio/transit/blob/0882a216e6e557b2d5e6e3617cd5d9bbb967024c/crates/time/src/timecode.rs#L6-L117).
They represent 13 rational cadences. Drop-frame changes label numbering
only. Preserve the [8,000–768,000 Hz input range](https://github.com/transit-audio/transit/blob/0882a216e6e557b2d5e6e3617cd5d9bbb967024c/crates/time/src/lib.rs#L39-L56).
For a sample rate H and a frame cadence N/D, define two separate operations.

- The frame containing signed sample S is `floor(S × N / (H × D))`.
- The first integer sample in frame F is `ceil(F × H × D / N)`.

Use signed 128-bit intermediate products. Avoid negating a signed 64-bit
minimum or taking its absolute value before widening. Report an error
when the requested sample or frame cannot fit in 64 bits. The frame
containing the earliest representable sample can start outside that range.

The current reverse conversion adds half the numerator before truncating
toward zero. These calculations at 48,000 Hz expose the difference.

| Cadence | Frame | Current sample | First sample | Consequence |
| --- | ---: | ---: | ---: | --- |
| 24 | −1 | −1,999 | −2,000 | Misses the first sample of an exact negative boundary |
| 24 | 1 | 2,000 | 2,000 | Positive exact boundary agrees |
| 30,000 / 1,001 | 2 | 3,203 | 3,204 | Sample 3,203 still belongs to frame 1 |

Preserve the existing calculation in a compatibility adapter if existing
sessions require it. Treat first-sample conversion as a distinct operation
until the owning callers explicitly adopt it. Never silently move a saved
session offset.

## Label boundaries

Validate minute and second fields in 0–59 and the frame field below the
nominal base. At 29.97 drop, skip labels 00 and 01 at the start of each
minute except every tenth. At 59.94 drop, skip 00 through 03. Apply the
sign to the whole count and keep elapsed hours beyond 23. The MIDI caller
can restrict this further.

| Boundary | 29.97 drop | 59.94 drop |
| --- | --- | --- |
| Last frame before minute 1 | 1,799 → 00:00:59;29 | 3,599 → 00:00:59;59 |
| First frame of minute 1 | 1,800 → 00:01:00;02 | 3,600 → 00:01:00;04 |
| First frame of minute 10 | 17,982 → 00:10:00;00 | 35,964 → 00:10:00;00 |
| One hour | 107,892 → 01:00:00;00 | 215,784 → 01:00:00;00 |

The [MIDI tests](https://github.com/transit-audio/transit/blob/0882a216e6e557b2d5e6e3617cd5d9bbb967024c/crates/ui-studio/src/midi_transport/tests.rs#L53-L80)
reject `00:01:00;00` at 29.97 drop. The [text path](https://github.com/transit-audio/transit/blob/0882a216e6e557b2d5e6e3617cd5d9bbb967024c/crates/time/src/timecode.rs#L132-L204)
accepts that label and maps it to frame 1,798. It also saturates the
magnitude of the most negative frame and can overflow when adding skipped
labels near the positive limit. Keep wide intermediates through label
construction. Return distinct errors for invalid fields, skipped labels
and overflow.

## Evidence and migration

Run `python tools/timecode_vectors.py` from the repository root. The
[independent model](../../tools/timecode_vectors.py) checks all 13 cadences
at ten sample rates. It enumerates the legal labels through one hour at
both drop rates and compares them to the block formula. It also checks
negative positions, skipped labels, signed limits and the three sample
examples above. This is mathematical evidence only. No Transit executable
or extracted Rust crate participated.

The library rejects skipped labels. No caller has been migrated. Existing
sessions must keep their stored offsets. Any legacy adapter belongs with the
application after 0.8.0. Verify the Rust implementation separately with
`cargo test -p transit-time-timecode --locked`. The tests enumerate legal
labels independently of the production conversion.

## Independent qualification · 2026-12-20

The implementer and test author worked separately from the published
[contract](../../crates/time/timecode/docs/adr/0001-boundaries.md). Neither
used application source or fixtures. The [Rust tests](../../crates/time/timecode/tests/pins.rs)
enumerate 2,984,076 nonnegative labels across all 15 modes in the first
hour and check each nonzero label with both signs. They also cover elapsed
hours beyond 23, invalid fields, skipped labels and both signed limits.
Integer inequalities check frame membership and first-sample minimality
at seven sample rates. No tolerance is allowed.

The following passed on Windows x86-64 MSVC and Linux x86-64 GNU under WSL
with Rust 1.90.0 and 1.99.1. The crate has no feature switches. ARM results
are compile-only. macOS execution remains pending.

~~~sh
cargo test -p transit-time-timecode --locked
cargo test -p transit-time-timecode --locked --release
cargo check -p transit-time-timecode --lib --target thumbv7em-none-eabihf --locked
~~~

### Timing baseline

Run `cargo bench -p transit-time-timecode --bench conversion --locked`.
The [benchmark](../../crates/time/timecode/benches/conversion.rs) converts
sample → frame → label → frame → first sample. It steps by 1,601 samples
at 48,000 Hz across negative and positive positions. Each mode gets one
warm-up and seven measured batches of 1,000,000 round trips.

Windows 11 Pro 10.0.26300, Ryzen 9 5900X, Rust 1.99.1 MSVC x86-64,
default bench profile. Host CPU load was 48% before and 49% after.
Times are ns per round trip. MAD is the median absolute deviation.

| Mode | Minimum | Median | MAD |
| --- | ---: | ---: | ---: |
| 24 | 54.60 | 55.68 | 0.59 |
| 29.97 drop | 54.01 | 56.97 | 2.69 |
| 59.94 drop | 53.92 | 55.38 | 0.81 |

These measurements establish an initial baseline on a loaded host.
There is no earlier independent implementation for comparison.
