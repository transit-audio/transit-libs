# MIDI, musical time and metering review

Review baseline [Transit c9959eae](https://github.com/transit-audio/transit/tree/c9959eae958fda25207facde59f2d5506c92405d).
Source references identify consumer behavior. The packages contain new
implementations and tests. Keep the application independent of this work
until [controlled adoption](../adr/0013-pinned-adoption.md) after PCM.

## MIDI

[Note text](../adr/0014-midi-notes.md) is independently useful. The
[chord command](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/crates/engine/src/cmd/midi_chord.rs#L65)
supplies C3 and a default octave. The [pad model](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/crates/model/src/pad_notes.rs#L59)
formats messages. [MIDI Learn](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/crates/ui-studio/src/midi_learn/edit.rs#L72)
accepts numbers as well as names. The original names file dates to
755f02fc. Commit e21d1012 established the two conventions and parser.
Keep preferences, string allocation, persisted labels, instrument tables,
serde and thiserror out of the library.

**Migration differences.** The library returns an optional display
value and an optional octave. Reject numbers over 127 before formatting.
Callers that need owned text can use to_string. Convert the application's
convention explicitly. Do not infer it from tuning or a global default.

**Checks.** All 128 valid names and octave numbers matched in both
conventions. An isolated Windows Rust 1.99.1 release probe compared
177,840 parser calls with the first 108 lines of Transit
`crates/midi/src/names.rs` with serde derives omitted. Both entry points
agreed. To reproduce, combine the following dimensions, adding two spaces
before each field and a trailing tab.

- Both conventions and defaults absent, 3, 4, −1, i32 minimum and maximum.
- Each character of `abcdefgABCDEFGHß♯１` or no letter.
- No accidental or one of `#`, `♯`, `♭`, `b`, `B`, `bb`, `##`, `♭#`, space.
- Decimal −12 through 13, absent, `-0`, `-`, `03`, `-01`, `+3`, `٠`,
  26 nines, 26 zeros followed by 4, `127`, `128`, `01 2`, `1x`.

Other candidates at this revision:

| Area | Evidence and disposition |
| --- | --- |
| Scales | `midi/src/scale.rs` introduced the current named masks in 8a2fb7c3. Engine `cmd/midi.rs:399` snaps an individual pitch with lower ties. Piano roll `keys/rows.rs:70` moves an anchored group without collapsing voices. Keep the serialized catalog and chord policy local. Reopen for shared mask operations independent of those policies. |
| Velocity | `midi/src/ops.rs:134` edits note selections. `dsp/src/midi_fx/velocity.rs` handles live note-ons with configurable min/max and offset. No common mapping beyond the seven-bit range was established. |
| Randomization | The 755f02fc generator in `midi/src/rng.rs` supplies edit operations. A seed alone cannot preserve outcomes if draw order changes. Require a second production caller with a matching sequence contract. |
| Messages | `midi/src/smf.rs:491` emits ordered file events. `midi-io/src/event.rs:56` classifies live releases, including pedal changes. A shared status byte does not define a file or stream codec. |

## Musical time

Follow-up: [conversion review](musical-time-review.md) and [decision 0016](../adr/0016-musical-time.md).

The [tempo map](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/crates/time/src/tempo.rs#L245-L290)
uses 960 ticks per quarter. Its segment accumulator dates to 755f02fc,
with a fractional interface in 569fae8f. The click (`mix/src/click.rs:81`)
and editing (`engine/src/cmd/event_more.rs:384`) consume rounded samples.
Clip following (`mix/src/follow_clips.rs:60`) uses fractional ticks.
The existing time package also depends on serde and thiserror.

At 48 kHz and 144 BPM, tick 195 is exactly 4062.5 samples. Binary64
samples per tick multiplied by 195 gives 4062.4999999999995. Rounding
to nearest with ties away from zero yields 4062 instead of 4063.
The [boundary probe](../../tools/tempo_boundaries.py) counts positive
half-sample ties for whole BPM from 60 through 180 and ticks 1 through
61,440. These are conversion differences, not established defects.

| Hz | Exact ties | Different rounded positions |
| ---: | ---: | ---: |
| 44,100 | 188,708 | 2,634 |
| 48,000 | 90,382 | 393 |
| 96,000 | 84,480 | 0 |

An isolated release build of Transit’s unchanged time sources on Windows
MSVC (Rust 1.99.1, original dependency versions) reproduced the counts
through TempoMap::tick_to_samples. Negative ticks mirrored them. With a
120 → 144 BPM change at tick 960, the same offset of 195 ticks instead
lands at 28,062.5 and rounds to 28,063. Adding the 24,000-sample segment
origin changes which binary64 values can be represented. Test segment
accumulation as well as individual durations.

[Timeline snapping](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/crates/time/src/grid.rs#L134-L160)
restarts at bars and compares sample distances. A 3/4 bar is 2,880 ticks.
The edit command's `bar` token (`engine/src/cmd/event.rs:256`) means
3,840 ticks. [MIDI quantization](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/crates/midi/src/ops.rs#L60-L74)
chooses the nearest swung line in ticks. Both prefer the earlier line on
ties, but their coordinates, origins and line sets differ.

**Defer extraction.** First resolve compatibility at half samples with
consumer fixtures for click placement, edits and fractional playback.
Cover negative positions, segment changes, odd meters and swing before
generalizing. Keep physical timecode independent of tempo.

## Metering

The [strip meter](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/crates/mix/src/lib.rs#L495-L508)
and [offline normalization](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/crates/dsp/src/offline.rs#L55-L74)
both reduce finite magnitudes, dating to 755f02fc. The latter signature
changed in 57557956. [Sample peak](../adr/0015-sample-peak.md) performs
only the reduction. Leave same-frame accumulation and channel linking
with callers. No code or fixtures from that revision were imported.

**Parity.** A private Windows release harness compared the strip scan with
the package on 16,777,216 individual binary32 words. Interpret the low
32 bits of i × 0x9e3779b9 as a sample, starting with i = 0. Both strip
and offline reductions matched the package on 65,536 successive blocks
of 256 words. For offline, split each block into channels of 117 and 139
samples and compare the linked peak. The [package tests](../../crates/audio/peak/tests/pins.rs)
also use an independent binary64 reference and exercise partitions.

**Performance.** Windows x86-64 MSVC, Ryzen 9 5900X, Rust 1.99.1,
release defaults. Load 12% → 20%. One warm-up followed by nine alternating
paired batches, each covering 8,388,608 samples. For timing only, interpret
the same words as signed integers and divide by 2³¹ in binary32. Black-box
each input slice and result. Minimum / median / MAD in ns per sample.

| Block | Original strip scan | Package |
| ---: | ---: | ---: |
| 16 | 0.643 / 0.653 / 0.008 | 0.376 / 0.377 / 0.002 |
| 64 | 0.598 / 0.602 / 0.002 | 0.306 / 0.309 / 0.002 |
| 512 | 0.652 / 0.655 / 0.002 | 0.302 / 0.308 / 0.001 |
| 65,536 | 0.645 / 0.648 / 0.001 | 0.280 / 0.281 / 0.001 |

Measure the complete strip and bounce before drawing conclusions about
callback or render time. The following operations remain separate.

- [RMS](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/crates/mix/src/meter_rms.rs)
  originated in 5efcfab2. Ten bins approximate a 300 ms window with
  weighted oldest-bin removal. Input silence advancement matters (7b9d2be1).
  No second owner of that precise window was established.
- [True peak](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/crates/dsp/src/meter.rs#L165-L176)
  includes filter history from 755f02fc. Bounce reads the result through
  `engine/src/io/bounce.rs:217`. Require coefficient provenance, start and
  end padding rules and independent inter-sample tests before extraction.
  Never use sample peak as a substitute for true peak.

## Repeat the checks

Run the [workspace checks](../../AGENTS.md#local-verification) and the
commands below with default features on x86-64 Windows MSVC and Linux
GNU. The local review used Rust 1.99.1 and repeated the affected package
tests and embedded library check with 1.90.0. The embedded target is a
compile check only. The consumer comparisons above use a separate copy
of the indicated application revision. The workspace needs no checkout
of Transit.

```sh
python tools/timecode_vectors.py
python tools/tempo_boundaries.py
cargo test -p transit-midi-notes -p transit-audio-peak -p transit-math-fft --locked
cargo test -p transit-midi-notes -p transit-audio-peak -p transit-math-fft --locked --release
cargo check -p transit-midi-notes -p transit-audio-peak -p transit-math-fft --locked --lib --target thumbv7em-none-eabihf
python tools/verification/review.py
python tools/verification/run.py
python tools/consumers.py
```
