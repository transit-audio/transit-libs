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
