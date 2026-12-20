//! Test-only packed transposed direct form II. No package links this module.
//! Each row has eight 32-bit lanes. Inputs are x, first, second, b0, b1, b2, a1, a2.
//! Results are output, two raw memories and output bits shifted left by one.
//! The shift discards the sign and exposes the exponent for the recovery check.
use std::arch::asm;

#[repr(C, align(32))]
struct Offset {
    prefix: u32,
    rows: [[f32; 8]; 8],
}

// Check every partial width using zero-padded scratch rows. Keep the
// inactive lanes observable so a cross-lane shuffle cannot go unnoticed.
pub fn check_tails() -> usize {
    let mut checked = 0;
    for width in 1..8 {
        let mut block = Offset { prefix: 0, rows: [[0.; 8]; 8] };
        assert_eq!(block.rows.as_ptr() as usize % 32, 4);
        for lane in 0..width {
            block.rows[0][lane] = (lane + 1) as f32;
            block.rows[3][lane] = 0.5;
            block.rows[4][lane] = 1.;
            block.rows[5][lane] = 2.;
        }
        let actual = compute(&block.rows);
        for lane in 0..8 {
            let x = if lane < width { (lane + 1) as f32 } else { 0. };
            let y = (x * 0.5).to_bits();
            let expected = [y, x.to_bits(), (x * 2.).to_bits(), y << 1];
            assert_eq!(actual.map(|row| row[lane]), expected, "tail width={width} lane={lane}");
        }
        checked += 1;
    }
    checked
}

#[inline(never)]
pub fn compute(input: &[[f32; 8]; 8]) -> [[u32; 8]; 4] {
    let mut result = [[0; 8]; 4];
    // SAFETY: The native baseline binary verifies ISA support before the
    // feature binary runs. The two arrays are disjoint. Unaligned loads
    // and stores touch one row per offset, or one half-row per ARM pass.
    // No stack, control register or undeclared scratch register is modified.
    #[cfg(target_arch = "x86_64")]
    unsafe {
        asm!(
            "vmovups ymm0, [{i}]",
            "vmulps ymm1, ymm0, [{i}+96]",
            "vaddps ymm1, ymm1, [{i}+32]",
            "vmulps ymm2, ymm0, [{i}+128]",
            "vmulps ymm3, ymm1, [{i}+192]",
            "vsubps ymm2, ymm2, ymm3",
            "vaddps ymm2, ymm2, [{i}+64]",
            "vmulps ymm3, ymm0, [{i}+160]",
            "vmulps ymm4, ymm1, [{i}+224]",
            "vsubps ymm3, ymm3, ymm4",
            "vpslld ymm4, ymm1, 1",
            "vmovups [{o}], ymm1",
            "vmovups [{o}+32], ymm2",
            "vmovups [{o}+64], ymm3",
            "vmovups [{o}+96], ymm4",
            i = in(reg) input.as_ptr(), o = in(reg) result.as_mut_ptr(),
            out("ymm0") _, out("ymm1") _, out("ymm2") _, out("ymm3") _, out("ymm4") _,
            options(nostack, preserves_flags)
        );
    }
    #[cfg(target_arch = "aarch64")]
    for half in [0, 4] {
        // SAFETY: See above. Offsets 0 and 4 select disjoint 16-byte halves.
        unsafe {
            asm!(
                "ldr q0, [{i}]",
                "ldr q1, [{i}, #96]",
                "fmul v1.4s, v0.4s, v1.4s",
                "ldr q2, [{i}, #32]",
                "fadd v1.4s, v1.4s, v2.4s",
                "ldr q2, [{i}, #128]",
                "fmul v2.4s, v0.4s, v2.4s",
                "ldr q3, [{i}, #192]",
                "fmul v3.4s, v1.4s, v3.4s",
                "fsub v2.4s, v2.4s, v3.4s",
                "ldr q3, [{i}, #64]",
                "fadd v2.4s, v2.4s, v3.4s",
                "ldr q3, [{i}, #160]",
                "fmul v3.4s, v0.4s, v3.4s",
                "ldr q4, [{i}, #224]",
                "fmul v4.4s, v1.4s, v4.4s",
                "fsub v3.4s, v3.4s, v4.4s",
                "shl v4.4s, v1.4s, #1",
                "str q1, [{o}]",
                "str q2, [{o}, #32]",
                "str q3, [{o}, #64]",
                "str q4, [{o}, #96]",
                i = in(reg) input.as_ptr().cast::<f32>().add(half),
                o = in(reg) result.as_mut_ptr().cast::<u32>().add(half),
                out("v0") _, out("v1") _, out("v2") _, out("v3") _, out("v4") _,
                options(nostack, preserves_flags)
            );
        }
    }
    result
}
