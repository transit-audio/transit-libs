//! Research only. Never linked by a workspace package.
use super::kernel::*;
#[cfg(target_arch = "aarch64")]
use std::arch::aarch64::{
    vaddq_f32 as add, vdivq_f32 as div, vdupq_n_f32 as f, vld1q_f32 as load, vmulq_f32 as mul, vrndmq_f32 as floor, vsqrtq_f32 as sqrt,
    vst1q_f32 as store, vsubq_f32 as sub, *,
};
#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::{
    _mm256_add_ps as add, _mm256_div_ps as div, _mm256_floor_ps as floor, _mm256_loadu_ps as load, _mm256_mul_ps as mul, _mm256_set1_ps as f,
    _mm256_sqrt_ps as sqrt, _mm256_storeu_ps as store, _mm256_sub_ps as sub, *,
};
#[cfg(target_arch = "x86_64")]
const W: usize = 8;
#[cfg(target_arch = "aarch64")]
const W: usize = 4;
#[inline]
pub fn available() -> bool {
    #[cfg(target_arch = "x86_64")]
    return std::is_x86_feature_detected!("avx2");
    #[cfg(target_arch = "aarch64")]
    return std::arch::is_aarch64_feature_detected!("neon");
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn scale(n: __m256) -> __m256 {
    _mm256_castsi256_ps(_mm256_slli_epi32::<23>(_mm256_add_epi32(_mm256_cvttps_epi32(n), _mm256_set1_epi32(127))))
}
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
fn scale(n: float32x4_t) -> float32x4_t {
    vreinterpretq_f32_s32(vshlq_n_s32::<23>(vaddq_s32(vcvtq_s32_f32(n), vdupq_n_s32(127))))
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn reduce_v(x: __m256) -> (__m256, __m256) {
    let bits = _mm256_castps_si256(x);
    let e = _mm256_sub_epi32(_mm256_srli_epi32::<23>(_mm256_add_epi32(bits, _mm256_set1_epi32(0x400000))), _mm256_set1_epi32(127));
    (_mm256_castsi256_ps(_mm256_sub_epi32(bits, _mm256_slli_epi32::<23>(e))), _mm256_cvtepi32_ps(e))
}
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
fn reduce_v(x: float32x4_t) -> (float32x4_t, float32x4_t) {
    let bits = vreinterpretq_u32_f32(x);
    let e = vsubq_u32(vshrq_n_u32::<23>(vaddq_u32(bits, vdupq_n_u32(0x400000))), vdupq_n_u32(127));
    (vreinterpretq_f32_u32(vsubq_u32(bits, vshlq_n_u32::<23>(e))), vcvtq_f32_s32(vreinterpretq_s32_u32(e)))
}
#[cfg_attr(target_arch = "x86_64", target_feature(enable = "avx2"))]
#[cfg_attr(target_arch = "aarch64", target_feature(enable = "neon"))]
#[inline(never)]
unsafe fn packed<const K: u8>(xs: &[f32], ys: &[f32], out: &mut [f32]) -> usize {
    let end = out.len() / W * W;
    for i in (0..end).step_by(W) {
        // SAFETY: all input/output lengths checked by dispatch, i+W <= end.
        let x = unsafe { load(xs.as_ptr().add(i)) };
        let z = if K == SQUARE {
            mul(x, x)
        } else if K == ROOT {
            sqrt(x)
        } else if K == QUARTER {
            sqrt(sqrt(x))
        } else if K == THREE_HALVES {
            mul(x, sqrt(x))
        } else if K == CUBE {
            mul(x, mul(x, x))
        } else {
            let a = match K {
                EXP => x,
                DB => mul(x, f(core::f32::consts::LOG2_10 / 20.)),
                PITCH => mul(x, f(1. / 12.)),
                _ => {
                    let (m, e) = reduce_v(x);
                    let t = div(sub(m, f(1.)), add(m, f(1.)));
                    let s = mul(t, t);
                    let mut u = add(f(1. / 7.), div(s, f(9.)));
                    for c in [1. / 5., 1. / 3., 1.] {
                        u = add(f(c), mul(s, u));
                    }
                    let log = add(e, mul(t, mul(f(2. * core::f32::consts::LOG2_E), u)));
                    // SAFETY: the second input length is checked for variable powers.
                    if K == LOG { log } else { mul(log, if K == FIX { f(0.7) } else { unsafe { load(ys.as_ptr().add(i)) } }) }
                }
            };
            if K == LOG {
                a
            } else {
                let n = floor(a);
                let r = sub(a, n);
                let mut v = f(0.0001707188938611104);
                for c in [0.0013333558146428441, 0.009618129107628477, 0.055504108664821576, 0.2402265069591007, 0.6931471805599453, 1.] {
                    v = add(f(c), mul(r, v));
                }
                mul(v, scale(n))
            }
        };
        // SAFETY: unique destination slice, exactly W remaining lanes or more.
        unsafe {
            store(out.as_mut_ptr().add(i), z);
        }
    }
    end
}
#[inline(never)]
pub fn dispatch<const K: u8>(x: &[f32], y: &[f32], out: &mut [f32]) -> Option<usize> {
    if out.len() != x.len() || (K == POW && y.len() != x.len()) {
        return None;
    }
    let mut done = 0;
    if available() && x.len() >= W && admissible::<K>(x, y) {
        // SAFETY: CPU checked and both active streams cover the complete output.
        done = unsafe { packed::<K>(x, y, out) };
    }
    for i in done..out.len() {
        out[i] = scalar::<K, FAST>(x[i], if K == POW { y[i] } else { 0. });
    }
    Some(done)
}
