# PCM conversion and pitch review

Reviewed [Transit at bfe05d5f](https://github.com/transit-audio/transit/tree/bfe05d5f88da9f1fe29c06feeb2dce4624efa7d8).
Scope covers the two Windows device adapters and competing pitch-ratio uses.
These are prospective consumers. No application migration has occurred.

## First priority · signed integer PCM

[WASAPI](https://github.com/transit-audio/transit/blob/bfe05d5f88da9f1fe29c06feeb2dce4624efa7d8/crates/audio-wasapi/src/convert.rs#L10-L64)
handles interleaved capture and render. Git blame dates the integer writes
to 799049de and reads to 08d8838e. Commit 5e464023 added comparisons against
stored cpal results. [ASIO](https://github.com/transit-audio/transit/blob/bfe05d5f88da9f1fe29c06feeb2dce4624efa7d8/crates/audio-asio/src/convert.rs#L1-L92)
introduced planar conversion in 5ff105c8 and explicitly describes mirroring
the private WASAPI scaling rules. These are related implementations.
Agreement between them cannot independently verify correctness.

Both use signed little-endian 16, packed 24 and full 32 bits. Their
[shared contract](../../crates/audio/pcm/docs/adr/0001-contract.md)
needs only core operations. No adapter source, captured samples, cpal
tables or driver types enter the library. Verify against mathematical
values and freshly constructed bytes. Keep ASIO low-aligned fields and
WASAPI left-aligned valid bits separate. Treating both as packed 24 would
change frame stride and amplitude.

Before adoption, run each adapter's capture and render tests, compare
actual device bytes and benchmark complete callbacks at equal block sizes.
Check padded formats separately. A scalar conversion test cannot establish
buffer layout, callback cost or driver compatibility.

See the [packed conversion measurements](../migrations/pcm-performance.md)
for the [first downstream trial](https://github.com/transit-audio/transit/issues/859).
The render fix requires a caller change. Updating the pin alone improves
capture only.

### Qualification

The [package tests](../../crates/audio/pcm/tests/pins.rs) exercise all
65,536 signed 16-bit codes and all 16,777,216 packed 24-bit codes in both
directions. They also cover 32-bit ties, endpoints and an integer
significand reference for quantization across all exponent fields.
Run `cargo test -p transit-audio-pcm --locked` in debug and with
`--release`. [Native checks](../../tools/verification/README.md) compare
the same 12 additional byte and sample observations in both profiles.

A separate Windows MSVC release check (Rust 1.99.1, default features)
matched Python on 1,000,000 inputs per encoder and 1,000,000 full-width
decodes. To repeat, for i from 0 through 999,999 use the low 32 bits of
i × 0x9e3779b9 as a little-endian word. Interpret it as binary32 for each
write. In Python, replace NaN with zero, clip to [−1, 1], multiply by
the full-scale magnitude in binary64, truncate with math.trunc and cap
at the positive maximum. Compare int.to_bytes with signed=True and
little-endian order. For reads, interpret the same word as signed,
divide by 2^31 in binary64 and compare `struct.pack("<f", value)` with
the decoded sample's little-endian bytes. This samples the 32-bit space.

## Second priority · investigate pitch before extracting

[Offline processing](https://github.com/transit-audio/transit/blob/bfe05d5f88da9f1fe29c06feeb2dce4624efa7d8/crates/dsp/src/offline.rs#L336)
and [render sizing](https://github.com/transit-audio/transit/blob/bfe05d5f88da9f1fe29c06feeb2dce4624efa7d8/crates/engine/src/cmd/audiosuite.rs#L63)
use the same binary64 ratio for a semitone shift (755f02fc and 3a702d9c).
The guard limits input size using a ±24 semitone range. The renderer
accepts ±48 and returns to the original length after stretching. Its
intermediate buffer must fit the guard for shared inputs.
[Sampler playback](https://github.com/transit-audio/transit/blob/bfe05d5f88da9f1fe29c06feeb2dce4624efa7d8/crates/sampler-core/src/voice.rs#L226)
is independent (0e139e82). It multiplies by the source rate ratio and
limits the step. Its [math backend](https://github.com/transit-audio/transit/blob/bfe05d5f88da9f1fe29c06feeb2dce4624efa7d8/crates/sampler-core/src/math.rs)
selects native power or libm by feature. Replacing power with portable
base-two exponentiation needs evidence on frame counts and accumulated
positions first. Keep rate limits, tuning and note policy local.

## Pitch experiment

Rust 1.99.1 release, default features, Windows MSVC and WSL Linux GNU
on x86-64. Use the locked portable library (libm 0.2.16). For each
integer cent c from −4,800 through +4,800, form two semitone inputs.

- Offline uses binary32 division of c by 100, widened to binary64.
- Sampler uses the integer quotient truncated toward zero plus the signed
  remainder divided by 100 in binary64. This models integral transpose,
  zero key offset and integral fine tuning.

Divide each by 12 in binary64. For that same rounded exponent compare
Rust native 2.0_f64.powf, portable pow with base 2 and portable exp2.
Each column below counts differing binary64 words out of 9,601.

| Input | Native Windows vs Linux | Windows native vs exp2 | Linux native vs exp2 | Portable pow vs exp2 |
| --- | ---: | ---: | ---: | ---: |
| Offline | 9 | 3 | 10 | 940 |
| Sampler | 5 | 7 | 10 | 869 |

Both portable operations agreed across hosts. At +11 semitones native
Windows returned `3ffe3437e7101343` and Linux `3ffe3437e7101344`.
The latter matched portable exp2. Compare each value to Python Decimal
2 raised to Decimal.from_float(exponent), converted to binary64.
At both 80 and 120 digits all sampled errors were at most one binary64
step. This measures exponentiation alone. It establishes no general bound.

For the 4,801 offline inputs within ±24, truncating 2^28 divided by
each ratio yielded identical input limits. For the sampler, start at
zero and add the step 48,000 times with equal source and host rates and
no looping. Equal steps necessarily give equal positions. Where steps
differed, native and exp2 ended at identical positions. Portable pow and
exp2 differed at three endpoints by at most 1.31 × 10⁻¹⁰ frames.
Endpoint agreement does not imply agreement at every sample.

**Defer extraction.** The [state fingerprint](https://github.com/transit-audio/transit/blob/bfe05d5f88da9f1fe29c06feeb2dce4624efa7d8/crates/sampler-core/src/voice.rs#L497-L511)
includes the step itself. Even a one-bit change matters there. Before
choosing a backend, compare actual voice state, loop boundaries, modulation
and offline render lengths with each consumer's existing fixtures.
No rendered audio, audible difference or application defect is inferred.
