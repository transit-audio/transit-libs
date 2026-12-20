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

Licensed under MIT OR Apache-2.0. See [NOTICE](NOTICE).
