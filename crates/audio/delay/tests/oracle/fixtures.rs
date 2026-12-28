pub const CAPACITIES: &[usize] = &[1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 127, 128, 129, 251, 257];

pub const SAMPLE_BITS: &[u32] = &[
    0x0000_0000,
    0x8000_0000,
    0x0000_0001,
    0x8000_0001,
    0x0000_0002,
    0x8000_0002,
    0x003f_ffff,
    0x803f_ffff,
    0x007f_fffe,
    0x807f_fffe,
    0x007f_ffff,
    0x807f_ffff,
    0x0080_0000,
    0x8080_0000,
    0x0080_0001,
    0x8080_0001,
    0x3380_0000,
    0xb380_0000,
    0x3eaa_aaab,
    0xbeaa_aaab,
    0x3eff_ffff,
    0x3f00_0000,
    0xbf00_0000,
    0x3f00_0001,
    0x3f7f_ffff,
    0x3f80_0000,
    0xbf80_0000,
    0x3f80_0001,
    0xbf80_0001,
    0x4000_0000,
    0xc000_0000,
    0x4b00_0000,
    0xcb00_0000,
    0x7eff_fffe,
    0xfeff_fffe,
    0x7eff_ffff,
    0xfeff_ffff,
    0x7f00_0000,
    0xff00_0000,
    0x7f7f_ffff,
    0xff7f_ffff,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0000,
    0xffc0_0000,
    0x7fc1_2345,
    0xffc5_4321,
    0x7f80_0001,
    0xff80_0001,
    0x7fbf_ffff,
    0xffbf_ffff,
    0x7fff_ffff,
    0xffff_ffff,
];

pub const ZERO_FRACTIONS: &[u32] = &[0x0000_0000, 0x8000_0000];

pub const INTERIOR_FRACTIONS: &[u32] = &[
    0x0000_0001,
    0x0000_0002,
    0x003f_ffff,
    0x007f_ffff,
    0x0080_0000,
    0x0080_0001,
    0x3000_0000,
    0x32ff_ffff,
    0x3300_0000,
    0x3300_0001,
    0x337f_ffff,
    0x3380_0000,
    0x3380_0001,
    0x3400_0000,
    0x3d00_0000,
    0x3dff_ffff,
    0x3e00_0000,
    0x3e80_0000,
    0x3eaa_aaab,
    0x3eff_fffe,
    0x3eff_ffff,
    0x3f00_0000,
    0x3f00_0001,
    0x3f00_0002,
    0x3f2a_aaab,
    0x3f40_0000,
    0x3f7f_fffd,
    0x3f7f_fffe,
    0x3f7f_ffff,
];

pub const INVALID_FRACTIONS: &[u32] = &[
    0x8000_0001,
    0x807f_ffff,
    0x8080_0000,
    0xb300_0000,
    0xbe80_0000,
    0xbf00_0000,
    0xbf7f_ffff,
    0xbf80_0000,
    0xff7f_ffff,
    0x3f80_0000,
    0x3f80_0001,
    0x4000_0000,
    0x7f7f_ffff,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0000,
    0x7fc1_2345,
    0xffc5_4321,
    0x7f80_0001,
    0xff80_0001,
    0x7fbf_ffff,
    0xffff_ffff,
];

pub const ACCURACY_MAGNITUDES: &[u32] = &[
    0x0000_0000,
    0x0000_0001,
    0x0000_0002,
    0x0000_0003,
    0x0000_0005,
    0x0000_0011,
    0x0000_ffff,
    0x003f_ffff,
    0x0040_0000,
    0x0040_0001,
    0x007f_fffd,
    0x007f_fffe,
    0x007f_ffff,
    0x0080_0000,
    0x0080_0001,
    0x0080_0002,
    0x00ff_ffff,
    0x0100_0000,
    0x0100_0001,
    0x1000_0001,
    0x2000_0000,
    0x3000_0001,
    0x3380_0000,
    0x3eaa_aaab,
    0x3eff_ffff,
    0x3f00_0000,
    0x3f00_0001,
    0x3f7f_ffff,
    0x3f80_0000,
    0x3f80_0001,
    0x3fff_ffff,
    0x4000_0000,
    0x4b00_0001,
    0x5fff_ffff,
    0x6fff_ffff,
    0x7e00_0000,
    0x7eff_fffd,
    0x7eff_fffe,
    0x7eff_ffff,
];

// Each tuple contains the newer sample, the older sample and the fraction.
pub const DIRECTED_INTERIORS: &[(u32, u32, u32)] = &[
    (0x0000_0000, 0x8000_0000, 0x3f00_0000),
    (0x8000_0000, 0x0000_0000, 0x3f00_0000),
    (0x8000_0000, 0x8000_0000, 0x0000_0001),
    (0x8000_0000, 0x8000_0000, 0x3f7f_ffff),
    (0x0000_0001, 0x0000_0001, 0x3f00_0000),
    (0x8000_0001, 0x8000_0001, 0x3f00_0000),
    (0x0000_0003, 0x0000_0003, 0x3f00_0000),
    (0x8000_0003, 0x8000_0003, 0x3f00_0000),
    (0x0000_0001, 0x8000_0001, 0x3f00_0000),
    (0x007f_ffff, 0x8080_0000, 0x3f00_0000),
    (0x0080_0000, 0x807f_ffff, 0x3eff_ffff),
    (0x0080_0001, 0x8080_0000, 0x3f00_0001),
    (0x3f80_0000, 0xbf80_0000, 0x3f00_0000),
    (0x3f80_0001, 0xbf80_0000, 0x3f00_0000),
    (0x3f80_0000, 0xbf80_0001, 0x3f00_0000),
    (0x3f80_0000, 0xbf80_0000, 0x3eff_ffff),
    (0x3f80_0000, 0xbf80_0000, 0x3f00_0001),
    (0x3f80_0000, 0x7eff_ffff, 0x0000_0001),
    (0x7eff_ffff, 0xfeff_ffff, 0x3eff_ffff),
    (0x7eff_ffff, 0xfeff_ffff, 0x3f00_0000),
    (0x7eff_ffff, 0xfeff_ffff, 0x3f00_0001),
    (0x7eff_ffff, 0x7eff_ffff, 0x3300_0000),
    (0x7eff_ffff, 0x7eff_ffff, 0x3300_0001),
    (0x7f7f_ffff, 0xff7f_ffff, 0x3f00_0000),
    (0x7f7f_ffff, 0x7f7f_ffff, 0x3380_0000),
    (0x7f7f_ffff, 0xff7f_ffff, 0x0000_0001),
    (0xff7f_ffff, 0x7f7f_ffff, 0x3f7f_ffff),
    (0x7f80_0000, 0xff80_0000, 0x3f00_0000),
    (0xff80_0000, 0x7f80_0000, 0x0000_0001),
    (0x7f80_0000, 0x0000_0000, 0x3f7f_ffff),
    (0x0000_0000, 0xff80_0000, 0x0000_0001),
    (0x7f80_0001, 0x3f80_0000, 0x3f00_0000),
    (0xffc5_4321, 0x7fc1_2345, 0x3f00_0000),
];

// Literal expectations provide a small cross-check on the ordered oracle.
// Each tuple contains a, b, f and the expected result.
pub const LITERAL_RESULTS: &[(u32, u32, u32, u32)] = &[
    (0x0000_0000, 0x0000_0000, 0x3f00_0000, 0x0000_0000),
    (0x8000_0000, 0x8000_0000, 0x3f00_0000, 0x8000_0000),
    (0x8000_0000, 0x0000_0000, 0x3f00_0000, 0x0000_0000),
    (0x0000_0001, 0x0000_0001, 0x3f00_0000, 0x0000_0000),
    (0x8000_0001, 0x8000_0001, 0x3f00_0000, 0x8000_0000),
    (0x0000_0003, 0x0000_0003, 0x3f00_0000, 0x0000_0004),
    (0x8000_0003, 0x8000_0003, 0x3f00_0000, 0x8000_0004),
    (0x0080_0000, 0x0000_0000, 0x3f00_0000, 0x0040_0000),
    (0x3f80_0000, 0xbf80_0000, 0x3f00_0000, 0x0000_0000),
    (0x3f80_0000, 0x4000_0000, 0x3e80_0000, 0x3fa0_0000),
    (0x4000_0000, 0x3f80_0000, 0x3f40_0000, 0x3fa0_0000),
    (0x3f80_0000, 0x0000_0000, 0x3300_0000, 0x3f80_0000),
    (0x3f80_0000, 0x0000_0000, 0x3300_0001, 0x3f7f_ffff),
    (0x3f80_0000, 0x0000_0000, 0x3f7f_ffff, 0x3380_0000),
    (0x7f80_0000, 0x3f80_0000, 0x3f00_0000, 0x7f80_0000),
    (0xbf80_0000, 0xff80_0000, 0x3f00_0000, 0xff80_0000),
];

pub fn invalid_ages(capacity: usize) -> [usize; 5] {
    [0, capacity.checked_add(1).unwrap(), capacity.checked_add(2).unwrap(), usize::MAX - 1, usize::MAX]
}

pub fn poisoned_storage(capacity: usize) -> Vec<f32> {
    let poison = [0x7f80_0001, 0xffc5_4321, 0x8000_0000, 0x7f80_0000, 0xff80_0000, 0x0000_0001, 0xbf80_0000, 0x7f7f_ffff];

    (0..capacity).map(|index| f32::from_bits(poison[index % poison.len()])).collect()
}

pub struct Sequence {
    state: u64,
}

impl Sequence {
    pub fn new(seed: u64) -> Self {
        assert_ne!(seed, 0);
        Self { state: seed }
    }

    pub fn word(&mut self) -> u32 {
        let mut value = self.state;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.state = value;
        (value ^ (value >> 32)) as u32
    }

    pub fn index(&mut self, count: usize) -> usize {
        assert_ne!(count, 0);
        self.word() as usize % count
    }

    pub fn sample(&mut self) -> f32 {
        f32::from_bits(self.word())
    }

    pub fn bounded_sample(&mut self) -> f32 {
        let raw = self.word();
        let sign = raw & 0x8000_0000;
        let magnitude = (raw & 0x7fff_ffff) % 0x7f00_0000;
        f32::from_bits(sign | magnitude)
    }

    pub fn interior(&mut self) -> f32 {
        f32::from_bits(1 + self.word() % 0x3f7f_ffff)
    }
}
