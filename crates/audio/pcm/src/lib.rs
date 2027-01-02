//! Sample conversion and per-channel source observations.
//! Infinities saturate by sign. Both zeros encode as silence.
//!
//! ```
//! use transit_audio_pcm::{decode_i24_le, encode_i24_le};
//! assert_eq!(decode_i24_le(encode_i24_le(-0.5)), -0.5);
//! ```
#![no_std]
#![forbid(unsafe_code)]

const SCALE_16: f32 = 32_768.0;
const SCALE_24: f32 = 8_388_608.0;
const SCALE_32: f32 = 2_147_483_648.0;

/// Decode a signed 16-bit sample exactly.
#[inline]
pub fn decode_i16_le(bytes: [u8; 2]) -> f32 {
    f32::from(i16::from_le_bytes(bytes)) * (1.0 / SCALE_16)
}

/// Decode a packed signed 24-bit sample exactly.
#[inline]
pub fn decode_i24_le([lo, mid, hi]: [u8; 3]) -> f32 {
    // Left alignment preserves the sign and gives the full-width decoder
    // exactly 24 significant bits or fewer.
    decode_i32_le([0, lo, mid, hi])
}

/// Decode 32 signed bits, rounding to nearest with ties to even.
/// The largest codes round to +1.0.
#[inline]
pub fn decode_i32_le(bytes: [u8; 4]) -> f32 {
    i32::from_le_bytes(bytes) as f32 * (1.0 / SCALE_32)
}

/// Truncate and saturate to signed 16-bit PCM. NaN becomes silence.
#[inline]
pub fn encode_i16_le(sample: f32) -> [u8; 2] {
    let code = (SCALE_16 * sample) as i16;
    code.to_le_bytes()
}

/// Truncate and saturate to packed signed 24-bit PCM. NaN becomes silence.
///
/// When the caller already iterates over individual sample slots, expose
/// the fixed destination width so the compiler can use direct stores.
///
/// ```
/// use transit_audio_pcm::encode_i24_le;
/// let mut buffer = [0_u8; 6];
/// let (slots, remainder) = buffer.as_chunks_mut::<3>();
/// assert!(remainder.is_empty());
/// for (slot, sample) in slots.iter_mut().zip([-0.5, 0.5]) {
///     *slot = encode_i24_le(sample);
/// }
/// assert_eq!(buffer, [0, 0, 192, 0, 0, 64]);
/// ```
#[inline]
pub fn encode_i24_le(sample: f32) -> [u8; 3] {
    let scaled = SCALE_24 * sample;
    let code = scaled.clamp(-SCALE_24, SCALE_24 - 1.0) as i32;
    let [lo, mid, hi, _] = code.to_le_bytes();
    [lo, mid, hi]
}

/// Truncate and saturate to signed 32-bit PCM. NaN becomes silence.
#[inline]
pub fn encode_i32_le(sample: f32) -> [u8; 4] {
    let code = (SCALE_32 * sample) as i32;
    code.to_le_bytes()
}

mod decode;
pub use decode::{ByteOrder, ChannelReport, DecodeError, Encoding, decode_interleaved};

mod boundary;
pub use boundary::{SanitizeCounts, SanitizeError, sanitize_interleaved, sanitize_planar};

mod codes;
pub use codes::{CodeError, SignedWidth};
