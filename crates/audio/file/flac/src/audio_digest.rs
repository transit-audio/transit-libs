// FLAC audio checksum only. MD5 (RFC 1321) provides no authentication.

// Word n (starting at one) is floor(2^32 * |sin(n radians)|).
const CONSTANTS: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be,
    0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c,
    0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1, 0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1,
    0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];

pub(crate) struct AudioDigest {
    state: [u32; 4],
    block: [u8; 64],
    bit_count: u64,
}

impl AudioDigest {
    pub(crate) fn new() -> Self {
        Self { state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476], block: [0; 64], bit_count: 0 }
    }

    // The low nine bits still give the block position after rollover.
    fn occupied(&self) -> usize {
        ((self.bit_count % 512) / 8) as usize
    }

    fn count(&mut self, bytes: u64) {
        self.bit_count = self.bit_count.wrapping_add(bytes.wrapping_mul(8));
    }

    fn length(&self) -> [u8; 8] {
        self.bit_count.to_le_bytes()
    }

    #[cfg(test)]
    pub(crate) fn test_length(&mut self, bytes: u64) -> [u8; 8] {
        self.count(bytes);
        self.length()
    }

    pub(crate) fn update(&mut self, mut bytes: &[u8]) {
        let mut start = self.occupied();
        self.count(bytes.len() as u64);
        while !bytes.is_empty() {
            let take = bytes.len().min(64 - start);
            let end = start + take;
            self.block[start..end].copy_from_slice(&bytes[..take]);
            if end < 64 {
                return;
            }
            self.compress();
            bytes = &bytes[take..];
            start = 0;
        }
    }

    pub(crate) fn finish(mut self) -> [u8; 16] {
        let used = self.occupied();
        self.block[used] = 0x80;
        self.block[used + 1..].fill(0);
        if used >= 56 {
            // The marker left too little room for the bit count.
            self.compress();
            self.block[..56].fill(0);
        }
        let length = self.length();
        self.block[56..].copy_from_slice(&length);
        self.compress();

        let mut digest = [0; 16];
        for (dest, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(self.state) {
            *dest = word.to_le_bytes();
        }
        digest
    }

    fn compress(&mut self) {
        let mut words = [0; 16];
        for (word, chunk) in words.iter_mut().zip(self.block.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*chunk);
        }

        let mut lanes = self.state;
        for (step, constant) in CONSTANTS.into_iter().enumerate() {
            let [a, b, c, d] = lanes;
            let (mix, index, shifts) = match step {
                0..16 => ((b & c) | (!b & d), step, [7, 12, 17, 22]),
                16..32 => ((d & b) | (!d & c), (5 * step + 1) % 16, [5, 9, 14, 20]),
                32..48 => (b ^ c ^ d, (3 * step + 5) % 16, [4, 11, 16, 23]),
                _ => (c ^ (b | !d), (7 * step) % 16, [6, 10, 15, 21]),
            };
            let delta = a.wrapping_add(mix).wrapping_add(words[index]).wrapping_add(constant).rotate_left(shifts[step % 4]);
            lanes = [d, b.wrapping_add(delta), b, c];
        }
        for (word, lane) in self.state.iter_mut().zip(lanes) {
            *word = word.wrapping_add(lane);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::AudioDigest;

    #[test]
    fn length_rollover_and_little_endian() {
        let mut state = AudioDigest::new();
        assert_eq!(state.test_length(u64::MAX), (u64::MAX - 7).to_le_bytes());
        assert_eq!(state.test_length(34), [8, 1, 0, 0, 0, 0, 0, 0]);
    }
    #[test]
    fn repeated_updates_preserve_the_message() {
        let input: [u8; 257] = core::array::from_fn(|i| i as u8);
        for size in [55, 56, 63, 64, 65, 119, 120, 121, 257] {
            let mut whole = AudioDigest::new();
            whole.update(&input[..size]);
            let expected = whole.finish();
            for chunk in [1, 7, 31, 63, 64, 65] {
                let mut split = AudioDigest::new();
                for part in input[..size].chunks(chunk) {
                    split.update(part);
                }
                assert_eq!(split.finish(), expected);
            }
        }
    }
    fn splits(input: &[u8], expected: [u8; 16]) {
        let len = input.len();
        for i in 0..=len {
            let mut d = AudioDigest::new();
            d.update(&input[..i]);
            d.update(&[]);
            d.update(&input[i..]);
            assert_eq!(d.finish(), expected, "split {i} of {len}");
        }
        for size in [1, 3, 7, 31, 63, 64, 65] {
            let mut d = AudioDigest::new();
            for chunk in input.chunks(size) {
                d.update(chunk);
            }
            assert_eq!(d.finish(), expected, "chunks of {size} over {len}");
        }
    }

    #[test]
    fn repeated_byte_padding_and_block_edges() {
        let cases: [(usize, u128); 5] = [
            (55, 0xef1772b6dff9a122358552954ad0df65),
            (56, 0x3b0c8ac703f828b04c6c197006d17218),
            (63, 0xb06521f39153d618550606be297466d5),
            (64, 0x014842d480b571495a4a0363793f7367),
            (65, 0xc743a45e0d2e6a95cb859adae0248435),
        ];
        for (len, hex) in cases {
            splits(&[b'a'; 65][..len], hex.to_be_bytes());
        }
    }
}
