const BLOCK: usize = 1024;
const BLOCKS: usize = 96;

// Each block has two ramps. Their starting values identify the block.
pub fn sample(channel: usize, index: usize) -> i32 {
    let block = (index / BLOCK) as i32;
    let offset = (index % BLOCK) as i32;
    match channel {
        0 => -24_000 + 317 * block + 7 * offset,
        1 => 26_000 - 401 * block - 11 * offset,
        _ => panic!("expected stereo channel"),
    }
}

fn crc(bytes: &[u8], width: u32, polynomial: u16) -> u16 {
    let top = 1 << (width - 1);
    let mut value = 0_u16;
    for &byte in bytes {
        value ^= u16::from(byte) << (width - 8);
        for _ in 0..8 {
            let feedback = if value & top == 0 { 0 } else { polynomial };
            value = (value << 1) ^ feedback;
        }
    }
    value & (top | (top - 1))
}

fn frame(out: &mut Vec<u8>, block: usize, lpc: bool) {
    let start = out.len();
    // Fixed blocking, 1024 samples at 48 kHz, independent stereo, 16 bits.
    out.extend([0xff, 0xf8, 0xaa, 0x18, block as u8]);
    out.push(crc(&out[start..], 8, 0x07) as u8);

    // Pack both subframes together, leaving any final padding bits zero.
    let mut used = 0;
    let mut put = |value: u16, width: usize| {
        for bit in (0..width).rev() {
            if used == 0 {
                out.push(0);
            }
            *out.last_mut().unwrap() |= (((value >> bit) & 1) as u8) << (7 - used);
            used = (used + 1) % 8;
        }
    };
    for channel in 0..2 {
        put(if lpc { 0x42 } else { 0x14 }, 8); // Order two, no wasted bits.
        for i in 0..2 {
            put(sample(channel, block * BLOCK + i) as u16, 16);
        }
        if lpc {
            put(2, 4); // Three-bit coefficients.
            put(0, 5); // No shift.
            put(2, 3);
            put(0b111, 3); // -1
        }
        // Both predictors reproduce the ramp exactly. One Rice partition
        // with parameter zero encodes each zero residual as a single one.
        put(0, 10);
        for _ in 2..BLOCK {
            put(1, 1);
        }
    }
    out.extend(crc(&out[start..], 16, 0x8005).to_be_bytes());
}

pub fn stream(lpc: bool, points: usize, unknown: bool) -> Vec<u8> {
    assert!(matches!(points, 0 | 1 | 4));
    let mut out = b"fLaC".to_vec();
    out.extend([if points == 0 { 0x80 } else { 0 }, 0, 0, 34]);
    out.extend((BLOCK as u16).to_be_bytes());
    out.extend((BLOCK as u16).to_be_bytes());
    out.extend([0; 6]); // Frame byte sizes unspecified.
    let total = if unknown { 0 } else { (BLOCK * BLOCKS) as u64 };
    let format = (48_000_u64 << 44) | (1 << 41) | (15 << 36) | total;
    out.extend(format.to_be_bytes());
    out.extend([0; 16]); // No digest.

    let mut audio = Vec::new();
    if points != 0 {
        out.extend([0x83, 0, 0, (18 * points) as u8]);
    }
    for block in 0..BLOCKS {
        if points != 0 && block.is_multiple_of(BLOCKS / points) {
            out.extend(((block * BLOCK) as u64).to_be_bytes());
            out.extend((audio.len() as u64).to_be_bytes());
            out.extend((BLOCK as u16).to_be_bytes());
        }
        frame(&mut audio, block, lpc);
    }
    out.extend(audio);
    out
}
