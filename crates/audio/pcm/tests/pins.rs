use transit_audio_pcm::*;

// Build little-endian bytes from independent integer weights.
fn bytes<const N: usize>(code: i64) -> [u8; N] {
    core::array::from_fn(|i| (code >> (8 * i)) as u8)
}

#[test]
fn exact_code_spaces() {
    for k in -32_768..32_768_i64 {
        let sample = (k as f64 / 32_768.) as f32;
        assert_eq!(decode_i16_le(bytes(k)).to_bits(), sample.to_bits(), "i16 {k}");
        assert_eq!(encode_i16_le(sample), bytes(k), "i16 {k}");
    }
    for k in -8_388_608..8_388_608_i64 {
        let sample = (k as f64 / 8_388_608.) as f32;
        assert_eq!(decode_i24_le(bytes(k)).to_bits(), sample.to_bits(), "i24 {k}");
        assert_eq!(encode_i24_le(sample), bytes(k), "i24 {k}");
    }
}

#[test]
fn nearest_even_and_endpoints() {
    for (code, bits) in [
        (0, 0),
        (1, 0x3000_0000),
        (-2_147_483_648, 0xbf80_0000),
        (2_147_483_647, 0x3f80_0000),
        (1_073_741_888, 0x3f00_0000),
        (1_073_742_016, 0x3f00_0002),
        (-1_073_741_888, 0xbf00_0000),
    ] {
        assert_eq!(decode_i32_le(bytes(code)).to_bits(), bits, "{code}");
    }
}

// Exact integer reference from binary32 sign, exponent and significand.
// All magnitudes at or above one saturate, including infinities.
fn quantize(x: f32, width: u32) -> i64 {
    let scale = 1_i64 << (width - 1);
    if x.is_nan() {
        return 0;
    }
    if x >= 1. {
        return scale - 1;
    }
    if x <= -1. {
        return -scale;
    }
    let raw = x.abs().to_bits();
    let significand = i64::from((raw & 0x007f_ffff) | 0x0080_0000);
    let shift = 127 + 23 - (raw >> 23);
    let code = (significand * scale).checked_shr(shift).unwrap_or(0);
    if x.is_sign_negative() { -code } else { code }
}

#[test]
fn exponent_sweep() {
    for high in 0..512 {
        for low in [0, 1, 0x12_3456, 0x40_0000, 0x7f_fffe, 0x7f_ffff] {
            let raw = (high << 23) | low;
            let x = f32::from_bits(raw);
            assert_eq!(encode_i16_le(x), bytes(quantize(x, 16)), "i16 {raw:08x}");
            assert_eq!(encode_i24_le(x), bytes(quantize(x, 24)), "i24 {raw:08x}");
            assert_eq!(encode_i32_le(x), bytes(quantize(x, 32)), "i32 {raw:08x}");
            let k = raw as i32;
            let expected = (f64::from(k) / 2_147_483_648.) as f32;
            assert_eq!(decode_i32_le(bytes(i64::from(k))).to_bits(), expected.to_bits(), "i32 {k}");
        }
    }
}
