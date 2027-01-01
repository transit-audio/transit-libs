# transit-audio-pcm

Read and write signed little-endian 16-, packed 24- and 32-bit PCM
samples without allocation or dependencies. Use one byte array per
sample. Select the width and channel layout in the caller.

~~~rust
use transit_audio_pcm::{decode_i24_le, encode_i24_le};

let bytes = encode_i24_le(-0.5);
assert_eq!(bytes, [0, 0, 192]);
assert_eq!(decode_i24_le(bytes), -0.5);
~~~

Input is linear amplitude. Writes truncate toward zero and saturate.
NaNs encode as silence. At 32 bits, conversion to f32 can lose low bits.
See the [sample contract](docs/adr/0001-contract.md) for edge cases.

For packed render, prefer a fixed three-byte destination. If a format
switch already supplies one sample slot as a mutable byte slice, use
`slot.first_chunk_mut::<3>()` and assign the encoded array directly.
Handle a missing slot under the caller's buffer policy. For a contiguous
buffer, see the `as_chunks_mut` example on `encode_i24_le`. Measure the
actual loop before migration. See the [decision](docs/adr/0002-packed-conversion.md).

Licensed under MIT OR Apache-2.0. See [NOTICE](NOTICE).

## Checked interleaved decoding

Binary64 narrowing requires round-to-nearest, ties-to-even and gradual
underflow. Disable flush-to-zero and denormals-are-zero for qualified
results. With flushing enabled a result in the binary32 subnormal range
can become signed zero. The decoder does not change the host environment.

Use [source observations](docs/adr/0005-observed-decode.md) to distinguish
nonfinite samples from finite values above unity. This conversion loses
precision for binary64 and wide integers. Keep the original bytes for
lossless use. A padding error commits only earlier complete frames.

~~~rust
use transit_audio_pcm::{ByteOrder, ChannelReport, Encoding, decode_interleaved};
let mut out = [0.0];
let mut report = [ChannelReport::default()];
let input = f64::MAX.to_le_bytes();
let frames = decode_interleaved(&input, Encoding::Float64(ByteOrder::Little),
                                1, 42, &mut out, &mut report).unwrap();
assert_eq!(frames, 1);
assert_eq!(report[0].first_over_one_frame, Some(42));
assert_eq!(report[0].narrowing_overflow, Some(1));
~~~

## Optional floating sample pass

For caller-owned buffers, map all nonfinite values to positive zero and
clip finite samples to [-1, 1]. The threshold controls counting
only. A refusal leaves both buffers unchanged. Handle it before using the
samples. SanitizeCounts replace the previous block's totals.

~~~rust
use transit_audio_pcm::{SanitizeCounts, sanitize_interleaved, sanitize_planar};

let mut left = [1.25, -1.0];
let mut right = [f32::NAN, 0.75];
let mut reports = [SanitizeCounts::default(); 2];
assert_eq!(sanitize_planar(&mut [&mut left, &mut right], 0.5, &mut reports), Ok(2));
assert_eq!(reports[0].at_rail, 2);
assert_eq!(reports[1].nonfinite, 1);
let mut packed = [1.25, f32::NAN, -1.0, 0.75];
assert_eq!(sanitize_interleaved(&mut packed, 2, 0.5, &mut reports), Ok(2));
assert_eq!(packed, [1.0, 0.0, -1.0, 0.75]);
~~~

See the [count identities](docs/adr/0003-amplitude.md).

## Exact integer planes

Use [signed code planes](docs/adr/0006-code-planes.md) to pack a window
of samples without passing through float. A 20-bit value occupies three
bytes. Negative samples keep the sign in the four high padding bits.
For playback, normalize each plane separately.

~~~rust
use transit_audio_pcm::SignedWidth;

let width = SignedWidth::new(20).unwrap();
let left = [0, -524_288];
let right = [0, 524_287];
let mut bytes = [0; 6];
width.pack_le(&[&left, &right], 1, &mut bytes).unwrap();
assert_eq!(bytes, [0, 0, 0xf8, 0xff, 0xff, 7]);

let mut samples = [0.0; 2];
width.normalize(&left, &mut samples).unwrap();
assert_eq!(samples, [0.0, -1.0]);
~~~
