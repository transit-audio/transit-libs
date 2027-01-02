pub fn time(i: usize, draw: i64, bpm: u64, us: u64, previous: u64, single: bool) -> u64 {
    // Nanosecond grid rounded once, noise quantized at 1e-9 of one unit.
    let scale = 1_000_000_000_i128;
    let den = i128::from(bpm) * scale;
    let num = scale * den + i as i128 * 2_500_000_000 * scale + i128::from(draw) * i128::from(us) * 1000 * i128::from(bpm);
    let (q, r) = (num / den, num % den);
    let stamp = (q + i128::from(2 * r > den || (2 * r == den && q % 2 == 1))) as u64;
    stamp.max(previous + u64::from(single))
}
