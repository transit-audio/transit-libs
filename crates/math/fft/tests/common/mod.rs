#![allow(dead_code)]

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
