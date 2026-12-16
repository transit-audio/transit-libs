#![allow(dead_code)]

pub mod dd;
/// FNV-1a 64 (the existing goldens' hash).
pub struct Fnv(pub u64);

impl Fnv {
    pub fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    pub fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 ^= u64::from(x);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    /// An `f32` output; every NaN hashes as one canonical pattern, because Rust leaves a NaN's sign and
    /// payload unspecified (x86 and AArch64 produce different default NaNs).
    pub fn f32(&mut self, x: f32) {
        self.bytes(&canon32(x).to_le_bytes());
    }
    pub fn f64(&mut self, x: f64) {
        self.bytes(&canon64(x).to_le_bytes());
    }
}

pub fn canon32(x: f32) -> u32 {
    if x.is_nan() { 0x7fc0_0000 } else { x.to_bits() }
}

pub fn canon64(x: f64) -> u64 {
    if x.is_nan() { 0x7ff8_0000_0000_0000 } else { x.to_bits() }
}

/// The spacing of `f32` values at the magnitude of `y` (2^-149 below the smallest normal).
pub fn ulp32(y: f64) -> f64 {
    let a = y.abs();
    if a < f64::from(f32::MIN_POSITIVE) {
        return f64::from(f32::from_bits(1));
    }
    let e = ((a.to_bits() >> 52) & 0x7ff) as i64 - 1023;
    f64::from_bits(((e - 23 + 1023) as u64) << 52)
}

/// Bits as a monotonically ordered integer, so the difference of two values counts the floats between.
pub fn ord32(x: f32) -> i64 {
    let b = x.to_bits();
    if b >> 31 == 1 { -i64::from(b & 0x7fff_ffff) } else { i64::from(b) }
}

pub fn ord64(x: f64) -> i128 {
    let b = x.to_bits();
    if b >> 63 == 1 { -i128::from(b & 0x7fff_ffff_ffff_ffff) } else { i128::from(b) }
}

/// Parses whitespace-separated hexadecimal `u32` values, skipping `#` comment lines and any line
/// whose first word is not hexadecimal (block headers).
pub fn hex_words(text: &str) -> Vec<Vec<u32>> {
    let mut blocks = vec![Vec::new()];
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        if line.starts_with("law ") {
            blocks.push(Vec::new());
            continue;
        }
        let block = blocks.last_mut().unwrap();
        block.extend(line.split_whitespace().map(|w| u32::from_str_radix(w, 16).expect("hex word")));
    }
    blocks.retain(|b| !b.is_empty());
    blocks
}
