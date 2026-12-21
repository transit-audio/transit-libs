// Study only. Substitute this function for the butterfly stage in a temporary FFT build.
#[inline(always)]
fn grouped_stage<T: Float, const INV: bool>(table: &[Complex<T>], x: &mut [Complex<T>], len: usize, stride: usize) {
    let half = len / 2;
    for block in x.chunks_exact_mut(len) {
        let (low, high) = block.split_at_mut(half);
        if half >= 4 {
            for (g, (x, y)) in low.as_chunks_mut::<4>().0.iter_mut().zip(high.as_chunks_mut::<4>().0).enumerate() {
                let w: [_; 4] = core::array::from_fn(|i| table[(g * 4 + i) * stride]);
                for i in 0..4 {
                    let (left, right, w) = (&mut x[i], &mut y[i], w[i]);
                    let (a, b) = (*left, *right);
                    let t = if INV {
                        Complex::new(w.re * b.re - w.im * b.im, w.re * b.im + w.im * b.re)
                    } else {
                        Complex::new(w.re * b.re + w.im * b.im, w.re * b.im - w.im * b.re)
                    };
                    *left = Complex::new(a.re + t.re, a.im + t.im);
                    *right = Complex::new(a.re - t.re, a.im - t.im);
                }
            }
            continue;
        }
        for ((left, right), w) in low.iter_mut().zip(high).zip(table.iter().step_by(stride)) {
            let (a, b) = (*left, *right);
            let t = if INV {
                Complex::new(w.re * b.re - w.im * b.im, w.re * b.im + w.im * b.re)
            } else {
                Complex::new(w.re * b.re + w.im * b.im, w.re * b.im - w.im * b.re)
            };
            *left = Complex::new(a.re + t.re, a.im + t.im);
            *right = Complex::new(a.re - t.re, a.im - t.im);
        }
    }
}
