//! Per-channel measurements for one in-place amplitude pass.

const SIGN: u32 = 1 << 31;
const ONE: u32 = 1.0_f32.to_bits();
const INF: u32 = f32::INFINITY.to_bits();

/// Overwritten once per successful call, in input channel order.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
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
pub enum BoundaryError {
    /// The limit was negative or nonfinite.
    Limit,
    /// Zero channels or a report length different from the channel count.
    Channels,
    /// Incomplete interleaved frame or unequal plane lengths.
    Shape,
}

fn validate(limit: f32, channels: usize, reports: &[Counts]) -> Result<u32, BoundaryError> {
    let word = limit.to_bits();
    let magnitude = word & !SIGN;
    if magnitude >= INF || (word & SIGN != 0 && magnitude != 0) {
        return Err(BoundaryError::Limit);
    }
    if channels == 0 || reports.len() != channels {
        return Err(BoundaryError::Channels);
    }
    Ok(magnitude)
}

impl Counts {
    #[inline]
    fn observe(&mut self, sample: &mut f32, threshold: u32) {
        let word = sample.to_bits();
        let magnitude = word & !SIGN;
        if magnitude >= INF {
            self.nonfinite += 1;
            *sample = 0.;
        } else {
            self.over_limit += usize::from(magnitude > threshold);
            self.at_rail += usize::from(magnitude >= ONE);
            if magnitude > ONE {
                self.clipped += 1;
                *sample = f32::from_bits((word & SIGN) | ONE);
            }
        }
    }
}

/// Zero nonfinite samples and clip finite samples to [-1, 1] in frame order.
/// The finite nonnegative limit affects only [Counts::over_limit].
/// Overwrite all reports and return the frame count, including for empty input.
/// See [BoundaryError] for validation order.
pub fn sanitize_interleaved(samples: &mut [f32], channels: usize, limit: f32, reports: &mut [Counts]) -> Result<usize, BoundaryError> {
    let threshold = validate(limit, channels, reports)?;
    if !samples.len().is_multiple_of(channels) {
        return Err(BoundaryError::Shape);
    }
    reports.fill(Counts::default());
    for frame in samples.chunks_exact_mut(channels) {
        for (report, sample) in reports.iter_mut().zip(frame) {
            report.observe(sample, threshold);
        }
    }
    Ok(samples.len() / channels)
}

/// Like [sanitize_interleaved], with one equally long plane per channel.
/// The returned count is the length of one plane.
pub fn sanitize_planar(planes: &mut [&mut [f32]], limit: f32, reports: &mut [Counts]) -> Result<usize, BoundaryError> {
    let threshold = validate(limit, planes.len(), reports)?;
    let frames = planes[0].len();
    if planes.iter().any(|p| p.len() != frames) {
        return Err(BoundaryError::Shape);
    }
    for (report, plane) in reports.iter_mut().zip(planes) {
        let mut counts = Counts::default();
        for sample in plane.iter_mut() {
            counts.observe(sample, threshold);
        }
        *report = counts;
    }
    Ok(frames)
}
