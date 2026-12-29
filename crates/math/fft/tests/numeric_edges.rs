use transit_math_fft::*;
#[test]
fn unscaled_dc_at_binary32_limit() {
    let mut w = vec![Complex::new(0., 0.); twiddle_len(256)];
    twiddles(&mut w).unwrap();
    let mut x = [Complex::new(f32::MAX, 0.); 256];
    forward(&w, &mut x).unwrap();
    assert!(!x[0].re.is_finite());
}
