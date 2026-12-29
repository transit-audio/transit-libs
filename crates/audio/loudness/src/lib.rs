//! See [`measurement`] for unweighted programme inputs. The original
//! integrated meters below take streams of K-weighted audio.
//!
//! Apply K weighting upstream and choose energy weights for the channel layout.
//! Start a new measurement when the layout changes.
//!
//! ```
//! use transit_audio_loudness::Integrated;
//!
//! let mut meter = Integrated::new(48_000, [1.0, 1.0]).unwrap();
//! // Synthetic post-filter samples with a combined energy of one.
//! for _ in 0..19_200 {
//!     meter.push(&[1.0, 0.0]);
//! }
//! assert_eq!(meter.gated_blocks(), 1);
//! assert_eq!(meter.integrated_lufs(), Some(-0.691));
//! meter.reset();
//! assert_eq!(meter.integrated_lufs(), None);
//! ```

#![no_std]
#![forbid(unsafe_code)]

pub mod measurement;

use transit_math_portable::f64 as portable;

const ABSOLUTE_GATE: f32 = -70.0;
const BIN_WIDTH: f32 = 0.05;
const BINS: usize = 1800;

#[derive(Clone, Copy, Default)]
struct Bin {
    count: u64,
    energy: f64,
}

fn lufs(energy: f64) -> f32 {
    (-0.691 + 10.0 * portable::log10(energy)) as f32
}

mod exact;
pub use exact::{CapacityExceeded, ExactIntegrated, required_blocks};

fn invalid_lanes(frame: &[f32]) -> usize {
    frame.iter().filter(|x| !x.is_finite()).count()
}

fn step_length(hz: u32) -> Option<u32> {
    (1_000..=1_536_000).contains(&hz).then(|| (hz + 5) / 10)
}

struct Windows<const N: usize> {
    weights: [f32; N],
    frames_per_step: u32,
    frames: u32,
    squares: [f64; N],
    recent: [f64; 4],
    filled: u8,
    weighted_end: u8,
}

impl<const N: usize> Windows<N> {
    fn valid_weights(weights: &[f32; N]) -> bool {
        weights.iter().all(|w| w.is_finite() && *w >= 0.0)
    }

    // Called only for validated layouts of at most 64 channels.
    fn weighted_end(weights: &[f32; N]) -> u8 {
        weights.iter().rposition(|&weight| weight != 0.0).map_or(0, |i| (i + 1) as u8)
    }

    fn new(hz: u32, weights: [f32; N]) -> Option<Self> {
        if !(1..=64).contains(&N) || !Self::valid_weights(&weights) {
            return None;
        }
        Some(Self {
            weights,
            frames_per_step: step_length(hz)?,
            frames: 0,
            squares: [0.0; N],
            recent: [0.0; 4],
            filled: 0,
            weighted_end: Self::weighted_end(&weights),
        })
    }

    #[inline(always)]
    fn push(&mut self, frame: &[f32; N]) -> Option<f64> {
        // Keep common stereo and surround layouts statically sized.
        let end = if N <= 8 { N } else { usize::from(self.weighted_end) };
        for (sum, &sample) in self.squares[..end].iter_mut().zip(frame) {
            // Zero energy leaves the nonnegative sum unchanged. Selecting
            // before widening lets independent channels advance together.
            let x = match (sample.is_finite(), N) {
                (true, _) => f64::from(sample),
                (false, 1) => continue, // Mono has no parallel lanes.
                (false, _) => 0.0,
            };
            *sum += x * x;
        }
        self.frames += 1;
        if self.frames == self.frames_per_step {
            return self.finish_step();
        }
        None
    }

    fn finish_step(&mut self) -> Option<f64> {
        let mut step = 0.0;
        for (sum, &weight) in self.squares.iter_mut().zip(&self.weights) {
            step += *sum * f64::from(weight) / f64::from(self.frames_per_step);
            *sum = 0.0;
        }
        self.frames = 0;

        // Keep newest first so every window has the same reduction order.
        self.recent.rotate_right(1);
        self.recent[0] = step;
        self.filled = (self.filled + 1).min(4);
        if self.filled < 4 {
            return None;
        }
        let [a, b, c, d] = self.recent;
        Some((a + b + c + d) / 4.0)
    }
}

/// An allocation-free loudness meter for `N` channels.
///
/// Prepare the meter outside the audio callback. Its inline histogram holds
/// 1,800 counts and energy sums (28,800 bytes), in addition to channel and
/// window state. Use `core::mem::size_of::<Integrated<N>>()` for the full size
/// on your target. Only [reading loudness](Self::integrated_lufs) and
/// [resetting](Self::reset) need to traverse the histogram during use.
pub struct Integrated<const N: usize> {
    windows: Windows<N>,
    accepted: u64,
    histogram: [Bin; BINS],
}

impl<const N: usize> Integrated<N> {
    /// Starts an empty measurement at the given sample rate in Hz.
    ///
    /// Returns `None` unless there are 1 to 64 channels, the rate is between
    /// 1,000 and 1,536,000 Hz inclusive, and every energy weight is finite
    /// and nonnegative. A weight of zero excludes that channel.
    pub fn new(hz: u32, weights: [f32; N]) -> Option<Self> {
        Some(Self { windows: Windows::new(hz, weights)?, accepted: 0, histogram: [Bin::default(); BINS] })
    }

    /// Clears all history, including partial windows, keeping rate and weights.
    pub fn reset(&mut self) {
        self.windows.frames = 0;
        self.windows.squares.fill(0.0);
        self.windows.recent.fill(0.0);
        self.windows.filled = 0;
        self.accepted = 0;
        self.histogram.fill(Bin::default());
    }

    /// Starts a fresh measurement with new energy weights at the same rate.
    ///
    /// Returns false without changing any state if a weight is negative or
    /// nonfinite. Otherwise returns true and clears all history, even when
    /// the weights are unchanged. A zero weight excludes that channel.
    ///
    /// This allocates nothing. Success clears all 1,800 bins in place.
    /// Callers detect layout changes and reset their K-weighting filters.
    #[must_use]
    pub fn reset_with_weights(&mut self, weights: [f32; N]) -> bool {
        if !Windows::<N>::valid_weights(&weights) {
            return false;
        }
        self.windows.weights = weights;
        self.windows.weighted_end = Windows::<N>::weighted_end(&weights);
        self.reset();
        true
    }

    /// Consumes one K-weighted sample per channel, in weight order.
    ///
    /// Finite samples contribute without clipping. Nonfinite samples contribute
    /// zero energy and still advance time. Each step lasts 100 ms rounded to
    /// the nearest frame (ties up). Starting at step four, each step completes
    /// a block spanning the last four steps. After `u64::MAX` accepted blocks
    /// the meter ignores further frames until reset.
    #[inline(always)]
    pub fn push(&mut self, frame: &[f32; N]) {
        if self.accepted == u64::MAX {
            return;
        }
        if let Some(energy) = self.windows.push(frame) {
            self.record(energy);
        }
    }

    /// Push as usual and count nonfinite inputs including zero-weight
    /// lanes. The count describes the offered frame even after saturation.
    #[must_use]
    pub fn push_with_report(&mut self, frame: &[f32; N]) -> usize {
        let count = invalid_lanes(frame);
        self.push(frame);
        count
    }

    fn record(&mut self, energy: f64) {
        if energy <= 1e-20 {
            return;
        }
        let level = lufs(energy);
        if level > ABSOLUTE_GATE {
            let index = ((level - ABSOLUTE_GATE) / BIN_WIDTH) as usize;
            let bin = &mut self.histogram[index.min(BINS - 1)];
            bin.count += 1;
            bin.energy += energy;
            self.accepted += 1;
        }
    }

    /// Counts completed blocks strictly above the absolute gate of −70 LUFS,
    /// before applying the relative gate.
    ///
    /// Within one measurement, an unchanged count guarantees the same
    /// [integrated reading](Self::integrated_lufs), including `None` or the
    /// exact bits of `Some`. This holds at saturation. Invalidate cached
    /// readings on [reset](Self::reset), a successful
    /// [weight reset](Self::reset_with_weights) or meter replacement.
    /// A rejected reset leaves the cache valid.
    pub fn gated_blocks(&self) -> u64 {
        self.accepted
    }

    /// Returns integrated loudness in LUFS, or `None` if no block survives
    /// both gates. Partial steps remain available for subsequent frames.
    ///
    /// The relative gate sits 10 LU below the loudness of all accepted blocks.
    /// A second pass includes only bins centered strictly above that gate.
    /// The 0.05 LU bins approximate this decision, with high values grouped
    /// into the last bin. Both passes use the original energy sums.
    ///
    /// If the gate reaches or exceeds the last bin center (about +19.975 LUFS),
    /// no bin survives. In that case this returns `None` even when
    /// [the absolute-gate count](Self::gated_blocks) is positive.
    pub fn integrated_lufs(&self) -> Option<f32> {
        if self.accepted == 0 {
            return None;
        }
        let mut total = 0.0;
        for bin in &self.histogram {
            total += bin.energy;
        }
        let gate = lufs(total / self.accepted as f64) - 10.0;
        let mut retained = Bin::default();
        for (i, bin) in self.histogram.iter().enumerate() {
            let center = ABSOLUTE_GATE + (i as f32 + 0.5) * BIN_WIDTH;
            if center > gate {
                retained.count += bin.count;
                retained.energy += bin.energy;
            }
        }
        (retained.count != 0).then(|| lufs(retained.energy / retained.count as f64))
    }
}

#[cfg(test)]
mod tests {
    use super::Integrated;

    fn assert_same_state<const N: usize>(a: &Integrated<N>, b: &Integrated<N>) {
        assert_eq!(a.windows.weights.map(f32::to_bits), b.windows.weights.map(f32::to_bits));
        assert_eq!(a.windows.frames_per_step, b.windows.frames_per_step);
        assert_eq!(a.windows.frames, b.windows.frames);
        assert_eq!(a.windows.squares.map(f64::to_bits), b.windows.squares.map(f64::to_bits));
        assert_eq!(a.windows.recent.map(f64::to_bits), b.windows.recent.map(f64::to_bits));
        assert_eq!(a.windows.filled, b.windows.filled);
        assert_eq!(a.windows.weighted_end, b.windows.weighted_end);
        assert_eq!(a.accepted, b.accepted);
        for (x, y) in a.histogram.iter().zip(&b.histogram) {
            assert_eq!(x.count, y.count);
            assert_eq!(x.energy.to_bits(), y.energy.to_bits());
        }
    }

    #[test]
    fn rejection_preserves_every_field_and_success_clears_saturation() {
        let mut meter = Integrated::new(1_005, [1., -0.]).unwrap();
        let mut control = Integrated::new(1_005, [1., -0.]).unwrap();
        for m in [&mut meter, &mut control] {
            for i in 0..477 {
                m.push(&[i as f32 / 512., 0.25]);
            }
        }
        assert!(!meter.reset_with_weights([0., f32::NAN]));
        assert_same_state(&meter, &control);

        // Seed the counter at its limit without processing 2^64 windows.
        for m in [&mut meter, &mut control] {
            m.accepted = u64::MAX;
            let bin = m.histogram.iter_mut().find(|bin| bin.count == 1).unwrap();
            bin.count = u64::MAX;
            bin.energy *= u64::MAX as f64;
        }
        assert!(!meter.reset_with_weights([2., -1.]));
        meter.push(&[1., 1.]);
        assert_same_state(&meter, &control);
        assert!(meter.reset_with_weights([0., 1.]));
        let fresh = Integrated::new(1_005, [0., 1.]).unwrap();
        assert_same_state(&meter, &fresh);
        for _ in 0..404 {
            meter.push(&[0., 1.]);
        }
        assert_eq!(meter.gated_blocks(), 1);
    }

    #[test]
    fn empty_prefix_still_advances_and_resets() {
        let mut m = Integrated::new(1_000, [-0.; 16]).unwrap();
        assert_eq!(m.windows.weighted_end, 0);
        for _ in 0..499 {
            m.push(&[f32::MAX; 16]);
        }
        assert_eq!((m.windows.frames, m.windows.filled, m.accepted), (99, 4, 0));
        assert_eq!(m.windows.squares.map(f64::to_bits), [0; 16]);
        m.reset();
        assert_same_state(&m, &Integrated::new(1_000, [-0.; 16]).unwrap());
        let mut sparse = [0.; 16];
        sparse[8] = f32::from_bits(1);
        assert!(m.reset_with_weights(sparse));
        assert_eq!(m.windows.weighted_end, 9);
        m.push(&[1.; 16]);
        assert_eq!(&m.windows.squares[..9], &[1.; 9]);
        assert_eq!(&m.windows.squares[9..], &[0.; 7]);
        assert!(!m.reset_with_weights([f32::NAN; 16]));
        assert_eq!(m.windows.weighted_end, 9);
    }

    fn check_sums<const N: usize>() {
        let mut meter = Integrated::new(48_000, [1.; N]).unwrap();
        let mut expected = [0_f64; N];
        let mut seed = 1_u32;
        for frame in 0..4_799 {
            let input = core::array::from_fn(|lane| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                match (frame + lane) % 97 {
                    0 => f32::NAN,
                    1 => f32::INFINITY,
                    2 => f32::NEG_INFINITY,
                    3 => -0.,
                    4 => f32::from_bits(1),
                    5 => f32::MIN_POSITIVE,
                    6 if frame > 4_500 => f32::MAX,
                    _ => (seed as i32 as f32) / 2_147_483_648.,
                }
            });
            meter.push(&input);
            for (lane, &sample) in input.iter().enumerate() {
                if sample.is_finite() {
                    let x = f64::from(sample);
                    expected[lane] += x * x;
                }
                assert_eq!(meter.windows.squares[lane].to_bits(), expected[lane].to_bits(), "N={N} frame={frame} lane={lane}");
            }
        }
    }

    #[test]
    fn every_partial_sum_matches_skipping_invalid_samples() {
        check_sums::<1>();
        check_sums::<2>();
        check_sums::<3>();
        check_sums::<4>();
        check_sums::<6>();
        check_sums::<8>();
        check_sums::<17>();
        check_sums::<64>();
    }
}
