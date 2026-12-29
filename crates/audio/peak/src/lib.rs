//! Stateless sample peak measurement in linear amplitude.
#![no_std]
#![forbid(unsafe_code)]

/// Greatest absolute finite sample without clipping. Ignore NaNs and
/// infinities. Empty, all-excluded and silent blocks return positive zero.
///
/// ```
/// use transit_audio_peak::sample_peak;
/// assert_eq!(sample_peak(&[-1.5, f32::INFINITY, 0.75]), 1.5);
/// assert_eq!(sample_peak(&[-0.0, f32::NAN]).to_bits(), 0);
/// ```
pub fn sample_peak(samples: &[f32]) -> f32 {
    // Unsigned order on signless IEEE words is magnitude order.
    let mut peak = 0;
    for sample in samples {
        let magnitude = sample.to_bits() & 0x7fff_ffff;
        if magnitude < f32::INFINITY.to_bits() {
            peak = peak.max(magnitude);
        }
    }
    f32::from_bits(peak)
}

/// Finite peak and number of excluded samples in one slice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeakReport {
    /// Same magnitude as [sample_peak].
    pub peak: f32,
    /// Number of NaNs and infinities, including both signs.
    pub nonfinite: usize,
}

/// Measure the peak and count exclusions in a single pass.
#[must_use]
pub fn sample_peak_report(samples: &[f32]) -> PeakReport {
    let mut peak = 0;
    let mut nonfinite = 0;
    for sample in samples {
        let magnitude = sample.to_bits() & 0x7fff_ffff;
        let finite = magnitude < f32::INFINITY.to_bits();
        peak = peak.max(if finite { magnitude } else { 0 });
        nonfinite += usize::from(!finite);
    }
    PeakReport { peak: f32::from_bits(peak), nonfinite }
}
