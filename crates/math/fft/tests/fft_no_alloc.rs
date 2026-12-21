//! Run without libtest because the allocator counts the whole process.
mod fft_support;

use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use std::{alloc::System, hint::black_box};
use transit_math_fft::{self as fft, Complex, Float, MAX_LEN, MIN_LEN};

#[global_allocator]
static ALLOC: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

fn every_entry_point<T: Float>() {
    for n in [MIN_LEN, MAX_LEN] {
        let mut tw = vec![Complex::<T>::default(); fft::twiddle_len(n)];
        let mut x = fft_support::cplx::<T>(3, n);
        let r = fft_support::real::<T>(4, n);
        let mut spec = vec![Complex::default(); n / 2 + 1];
        let mut y = vec![T::default(); n];
        let mut scratch = vec![Complex::default(); n / 2];
        let region = Region::new(ALLOC);
        let res = (|| {
            fft::twiddles(&mut tw)?;
            fft::forward(&tw, &mut x)?;
            fft::inverse(&tw, &mut x)?;
            fft::forward_real(&tw, &r, &mut spec)?;
            fft::inverse_real(&tw, &spec, &mut y, &mut scratch)?;
            assert!(fft::twiddles(&mut tw[..n / 2 - 1]).is_err());
            assert!(fft::forward(&tw, &mut x[..n - 1]).is_err());
            assert!(fft::inverse(&tw[..n / 2 - 1], &mut x).is_err());
            assert!(fft::forward_real(&tw, &r, &mut spec[..n / 2]).is_err());
            assert!(fft::inverse_real(&tw, &spec, &mut y, &mut scratch[..n / 2 - 1]).is_err());
            Ok::<(), fft::FftError>(())
        })();
        black_box((&tw, &x, &spec, &y, &scratch));
        let stats = region.change();
        assert_eq!(res, Ok(()));
        assert!(stats.allocations == 0 && stats.deallocations == 0 && stats.reallocations == 0, "n = {n}: {stats:?}");
    }
}

fn main() {
    let control = Region::new(ALLOC);
    drop(black_box(vec![0u8; 64]));
    let stats = control.change();
    assert!(stats.allocations > 0 && stats.deallocations > 0, "allocator control failed");

    every_entry_point::<f32>();
    every_entry_point::<f64>();
    println!("FFT allocation checks passed for f32 and f64 at {MIN_LEN} and {MAX_LEN}");
}
