//! Per-channel measurements for one in-place amplitude pass.

const SIGN: u32 = 1 << 31;
const ONE: u32 = 1.0_f32.to_bits();
const INF: u32 = f32::INFINITY.to_bits();

/// Overwritten once per successful call, in input channel order.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct SanitizeCounts {
    /// Number of NaNs and infinities replaced by positive zero.
    pub nonfinite: usize,
    /// Finite input magnitudes strictly above the caller's limit.
    pub over_limit: usize,
    /// Output magnitudes equal to one, including unchanged rails.
    pub at_rail: usize,
    /// Finite input magnitudes strictly above one.
    pub clipped: usize,
}

/// First failed check. Neither samples nor reports are modified on failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SanitizeError {
    /// The limit was negative or nonfinite.
    Limit,
    /// Zero channels or a report length different from the channel count.
    Channels,
    /// Incomplete interleaved frame or unequal plane lengths.
    Shape,
}

fn validate(limit: f32, channels: usize, reports: &[SanitizeCounts]) -> Result<u32, SanitizeError> {
    let word = limit.to_bits();
    let magnitude = word & !SIGN;
    if magnitude >= INF || (word & SIGN != 0 && magnitude != 0) {
        return Err(SanitizeError::Limit);
    }
    if channels == 0 || reports.len() != channels {
        return Err(SanitizeError::Channels);
    }
    Ok(magnitude)
}

// Every nonfinite word exceeds every valid limit and both rail tests.
// Remove these contributions once per channel after summing.
#[inline(always)]
fn classify(sample: &mut f32, threshold: u32) -> [u32; 4] {
    let word = sample.to_bits();
    let mag = word & !SIGN;
    let invalid = mag >= INF;
    let limited = (word & SIGN) | mag.min(ONE);
    // All ones for finite words, all zeros for either infinity or any NaN.
    *sample = f32::from_bits(limited & 0u32.wrapping_sub(u32::from(!invalid)));
    [invalid as u32, (mag > threshold) as u32, (mag >= ONE) as u32, (mag > ONE) as u32]
}

impl SanitizeCounts {
    #[inline]
    fn add(&mut self, [bad, over, rail, clip]: [u32; 4]) {
        self.nonfinite += bad as usize;
        self.over_limit += (over - bad) as usize;
        self.at_rail += (rail - bad) as usize;
        self.clipped += (clip - bad) as usize;
    }
}

#[inline(always)]
fn scan<const N: usize>(samples: &mut [f32], threshold: u32, reports: &mut [SanitizeCounts; N]) {
    *reports = [SanitizeCounts::default(); N];
    // The tile size is divisible by both contiguous strides. Each u32
    // partial count is bounded by the number of samples in the tile.
    if samples.len() <= 65_536 {
        accumulate_group(samples, N, 0, threshold, reports);
        return;
    }
    for block in samples.chunks_mut(65_536) {
        accumulate_group(block, N, 0, threshold, reports);
    }
}

#[inline]
fn contiguous<const N: usize>(samples: &mut [f32], threshold: u32, reports: &mut [SanitizeCounts; N]) {
    // At unity the strict threshold and clipping comparisons coincide.
    if threshold == ONE { scan(samples, ONE, reports) } else { scan(samples, threshold, reports) }
}

// Process up to four adjacent channels per pass over a tile. Every sample
// belongs to exactly one group. Keep the strided working set bounded.
#[inline(always)]
fn accumulate_group<const N: usize>(block: &mut [f32], stride: usize, start: usize, threshold: u32, dst: &mut [SanitizeCounts; N]) {
    let mut lanes = [[0u32; 4]; N];
    for frame in block.chunks_exact_mut(stride) {
        let f = &mut frame[start..start + N];
        for i in 0..N {
            let flags = classify(&mut f[i], threshold);
            for (sum, v) in lanes[i].iter_mut().zip(flags) {
                *sum += v;
            }
        }
    }
    for (r, lane) in dst.iter_mut().zip(lanes) {
        r.add(lane);
    }
}

#[inline(always)]
fn wide(samples: &mut [f32], threshold: u32, reports: &mut [SanitizeCounts], channels: usize) {
    reports.fill(SanitizeCounts::default());
    for block in samples.chunks_mut(channels.saturating_mul(256)) {
        let (groups, tail) = reports.as_chunks_mut::<4>();
        for (index, dst) in groups.iter_mut().enumerate() {
            accumulate_group(block, channels, index * 4, threshold, dst);
        }
        if !tail.is_empty() {
            for frame in block.chunks_exact_mut(channels) {
                for (r, s) in tail.iter_mut().zip(&mut frame[groups.len() * 4..]) {
                    r.add(classify(s, threshold));
                }
            }
        }
    }
}

/// Zero nonfinite samples and clip finite samples to [-1, 1] in frame order.
/// The finite nonnegative limit affects only [SanitizeCounts::over_limit].
/// Overwrite all reports and return the frame count, including for empty input.
/// See [SanitizeError] for validation order.
pub fn sanitize_interleaved(samples: &mut [f32], channels: usize, limit: f32, reports: &mut [SanitizeCounts]) -> Result<usize, SanitizeError> {
    let threshold = validate(limit, channels, reports)?;
    match reports {
        [mono] => {
            contiguous(samples, threshold, core::array::from_mut(mono));
            Ok(samples.len())
        }
        [left, right] => {
            if !samples.len().is_multiple_of(2) {
                return Err(SanitizeError::Shape);
            }
            let mut pair = [SanitizeCounts::default(); 2];
            contiguous(samples, threshold, &mut pair);
            [*left, *right] = pair;
            Ok(samples.len() / 2)
        }
        _ => {
            if !samples.len().is_multiple_of(channels) {
                return Err(SanitizeError::Shape);
            }
            // Keep the stride constant for common wide layouts. This lets
            // the compiler simplify indexing across four-channel groups.
            match channels {
                8 => wide(samples, threshold, reports, 8),
                16 => wide(samples, threshold, reports, 16),
                _ => wide(samples, threshold, reports, channels),
            }
            Ok(samples.len() / channels)
        }
    }
}

/// Like [sanitize_interleaved], with one equally long plane per channel.
/// The returned count is the length of one plane.
pub fn sanitize_planar(planes: &mut [&mut [f32]], limit: f32, reports: &mut [SanitizeCounts]) -> Result<usize, SanitizeError> {
    let threshold = validate(limit, planes.len(), reports)?;
    let frames = planes[0].len();
    if planes.iter().any(|p| p.len() != frames) {
        return Err(SanitizeError::Shape);
    }
    for (report, plane) in reports.iter_mut().zip(planes) {
        contiguous(plane, threshold, core::array::from_mut(report));
    }
    Ok(frames)
}
