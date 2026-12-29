//! One output sample at a fractional source position (ADR 0056, decisions 8.3 and 8.5).

use core::ops::Range;
use transit_math_portable::f64 as m64;

use crate::table::{PHASES, SincTable, ZERO_CROSSINGS};

/// The largest rate the reader takes (decision 5.2's upper bound on `q`): above it the tap count, and
/// so the work per sample, would grow without the bound decision 8.8 budgets.
pub const MAX_RATE: f64 = 32.0;
/// The largest position magnitude the reader takes, 2^50 frames: a position this large still carries a
/// fraction (two bits), and the read never panics up to it.
///
/// This accepted domain is wider than the one where decision 8.4's bounds hold for the position a
/// caller means. Rounding the position to f64 moves it by up to half an ulp of `x`, a phase error of
/// at most `2π·(0.42/max(1, q))·ulp(x)/2` at the passband edge, which adds to the reader's own error. The
/// bounds leave about 0.5 dB of margin over the worst reader error (1.3e-5 below the −73 dB bound,
/// 7e-6 below −78 dB at q >= 1.5, where the edge frequency is at most 0.28 of the source rate), and the
/// added error stays inside that margin while `|x| < 2^35` (ulp 2^-17: 1.0e-5 at q <= 1, 6.7e-6 at
/// q = 1.5). 2^35 frames is 8.3 days at 48 kHz. The position error alone stays below −73 dB up to about
/// 2^39 and reaches it near 2^40.
///
/// Callers compute each position directly, as `x0 + n·q` with an integer `n` (or rebase `x0`), never by
/// adding `q` once per sample: the sum's rounding accumulates into a rate error (around 10 frames over
/// an hour at 96 kHz).
pub const MAX_POSITION: f64 = (1u64 << 50) as f64;

/// A source the reader takes its taps from: frames of one or more channels at integer indices.
///
/// A frame outside the source reads 0 (decision 8.5: before the file's first frame or past its last).
/// A frame the source does not have yet (a disk window or an input ring not filled) also reads 0 here;
/// counting that miss is the caller's business. The reader asks only for the frames in
/// [`taps`]`(x, q)`, in ascending order.
pub trait Frames {
    /// Channels the source has.
    fn channels(&self) -> usize;
    /// Channel `channel`'s sample at frame `frame`, or 0 outside the source.
    fn sample(&self, channel: usize, frame: i64) -> f32;
}

/// One channel over a borrowed slice, frame 0 at index 0.
#[derive(Debug, Clone, Copy)]
pub struct Mono<'a>(pub &'a [f32]);

impl Frames for Mono<'_> {
    fn channels(&self) -> usize {
        1
    }

    #[inline]
    fn sample(&self, channel: usize, frame: i64) -> f32 {
        if channel != 0 || frame < 0 {
            return 0.0;
        }
        usize::try_from(frame).ok().and_then(|i| self.0.get(i)).copied().unwrap_or(0.0)
    }
}

/// Interleaved frames over a borrowed slice (`channels` samples a frame, frame 0 first). A trailing
/// partial frame is not part of the source.
#[derive(Debug, Clone, Copy)]
pub struct Interleaved<'a> {
    data: &'a [f32],
    channels: usize,
    frames: usize,
}

impl<'a> Interleaved<'a> {
    /// Interleaved `data` of `channels` channels (at least 1).
    #[must_use]
    pub fn new(data: &'a [f32], channels: usize) -> Interleaved<'a> {
        let channels = channels.max(1);
        Interleaved { data, channels, frames: data.len() / channels }
    }

    /// Whole frames in the source.
    #[must_use]
    pub fn frames(&self) -> usize {
        self.frames
    }
}

impl Frames for Interleaved<'_> {
    fn channels(&self) -> usize {
        self.channels
    }

    #[inline]
    fn sample(&self, channel: usize, frame: i64) -> f32 {
        match usize::try_from(frame) {
            Ok(f) if f < self.frames && channel < self.channels => self.data[f * self.channels + channel],
            _ => 0.0,
        }
    }
}

/// Stereo frames in left, right order. For a flat stereo buffer use
/// `samples.as_chunks::<2>().0` to borrow the complete frames.
impl Frames for [[f32; 2]] {
    fn channels(&self) -> usize {
        2
    }

    #[inline]
    fn sample(&self, channel: usize, frame: i64) -> f32 {
        let Ok(index) = usize::try_from(frame) else { return 0.0 };
        self.get(index).and_then(|pair| pair.get(channel)).copied().unwrap_or(0.0)
    }
}

/// One borrowed slice per channel (planar), each with frame 0 at index 0; a shorter channel reads 0
/// past its end.
#[derive(Debug, Clone, Copy)]
pub struct Planar<'a>(pub &'a [&'a [f32]]);

impl Frames for Planar<'_> {
    fn channels(&self) -> usize {
        self.0.len()
    }

    #[inline]
    fn sample(&self, channel: usize, frame: i64) -> f32 {
        let Ok(f) = usize::try_from(frame) else { return 0.0 };
        self.0.get(channel).and_then(|c| c.get(f)).copied().unwrap_or(0.0)
    }
}

/// Whether the reader takes this position and rate: `x` finite with |x| ≤ [`MAX_POSITION`], `q` in
/// `(0, MAX_RATE]`. For anything else [`read_frame`] writes silence.
#[inline]
#[must_use]
pub fn accepts(x: f64, q: f64) -> bool {
    q > 0.0 && q <= MAX_RATE && (-MAX_POSITION..=MAX_POSITION).contains(&x)
}

/// The tap reach in source frames, `16·max(1, q)`: every tap lies strictly within this distance of the
/// position. For a streaming caller at a fixed rate it is the reader's latency (look-ahead) in source
/// frames: 16 at `q ≤ 1`, `16·q` above.
#[inline]
#[must_use]
pub fn reach(q: f64) -> f64 {
    ZERO_CROSSINGS as f64 * if q > 1.0 { q } else { 1.0 }
}

/// The halo a buffered caller keeps on each side of the read position, `ceil(16·max(1, q)) + 1` frames
/// (decision 8.6): every frame [`taps`] can return lies within it.
#[must_use]
pub fn halo(q: f64) -> usize {
    let r = reach(q.min(MAX_RATE));
    let c = r as usize;
    (if (c as f64) < r { c + 1 } else { c }) + 1
}

/// The direct-index path (decision 5.3): at `q = 1` exactly and an integer position, the read is the
/// source frame itself, bit for bit, and the caller indexes it directly instead of calling the reader.
/// `Some(frame)` then; `None` for every other rate or position.
#[inline]
#[must_use]
pub fn direct(x: f64, q: f64) -> Option<i64> {
    if q != 1.0 || !accepts(x, q) {
        return None;
    }
    let k = x as i64;
    if k as f64 == x { Some(k) } else { None }
}

#[inline]
fn tap_u(x: f64, frame: f64, scale: f64) -> f64 {
    (x - frame).abs() / scale
}

/// The frames the reader reads for one output sample at position `x` and rate `q` (decision 8.3):
/// every integer `k` whose scaled distance `u = |x − k| / max(1, q)`, formed in binary64, is below 16.
/// Empty when [`accepts`] refuses. At most `ceil(32·max(1, q))` frames, so at most 1,024.
#[must_use]
pub fn taps(x: f64, q: f64) -> Range<i64> {
    if !accepts(x, q) {
        return 0..0;
    }
    let m = q.max(1.0);
    let r = reach(q);
    let limit = ZERO_CROSSINGS as f64;
    // Candidates two past the reach on each side, then trimmed by the exact test. The test is monotone
    // in |x − k|, so the taps are contiguous; at most three trims a side are ever needed (rounding of
    // `x ± r` moves a candidate by less than one frame), and the loops are bounded by four.
    let mut first = m64::floor(x - r) as i64 - 1;
    let mut last = m64::ceil(x + r) as i64 + 1;
    for _ in 0..4 {
        if tap_u(x, first as f64, m) < limit {
            break;
        }
        first += 1;
    }
    for _ in 0..4 {
        if tap_u(x, last as f64, m) < limit {
            break;
        }
        last -= 1;
    }
    first..last + 1
}

/// One output frame at source position `x` and rate `q` (decision 8.3), one value per channel in
/// `out` (channels past the source's read 0).
///
/// For every tap `k` of [`taps`]`(x, q)` in ascending order: `u = |x − k| / max(1, q)` in `f64`, the
/// coefficient [`SincTable::coefficient`]`(u)` in `f32`, and per channel `acc += sample·coefficient` in
/// `f32` from `acc = 0`; then, for `q > 1`, `acc·(1/q as f32)`. No fused multiply-add. The output
/// depends only on the source frames, `x` and `q`: no state, so a block split, a seek or a loop wrap
/// changes nothing. At `q ≤ 1` and an integer `x` it is the source frame exactly (a −0.0 sample reads
/// +0.0). A position or rate [`accepts`] refuses writes silence.
///
/// Real time: no allocation, no lock; at most 1,024 taps per frame per channel.
#[inline]
pub fn read_frame<S: Frames + ?Sized>(table: &SincTable, src: &S, x: f64, q: f64, out: &mut [f32]) {
    out.fill(0.0);
    let n = out.len().min(src.channels());
    let out = &mut out[..n];
    let range = taps(x, q);
    if n == 0 || range.is_empty() {
        return;
    }
    // Keep stereo sums local while preserving the source's frame and channel order.
    if let [left, right] = out {
        let mut l = 0.0;
        let mut r = 0.0;
        accumulate(table, x, q, range, |k, c| {
            l += src.sample(0, k) * c;
            r += src.sample(1, k) * c;
        });
        *left = l;
        *right = r;
    } else {
        accumulate(table, x, q, range, |k, c| {
            for (ch, acc) in out.iter_mut().enumerate() {
                *acc += src.sample(ch, k) * c;
            }
        });
    }
    if q > 1.0 {
        let scale = (1.0 / q) as f32;
        for acc in out.iter_mut() {
            *acc *= scale;
        }
    }
}

#[inline(always)]
fn accumulate(table: &SincTable, x: f64, q: f64, mut range: Range<i64>, mut tap: impl FnMut(i64, f32)) {
    let m = q.max(1.0);
    if let Some(step) = table_stride(x, m) {
        let below = m64::floor(x) as i64;
        let (mut i, f) = table.split((x - range.start as f64) / m);
        for k in range.start..below + 1 {
            tap(k, table.at(i, f));
            i = i.wrapping_sub(step);
        }
        if below + 1 < range.end {
            let (mut i, f) = table.split(((below + 1) as f64 - x) / m);
            for k in below + 1..range.end {
                tap(k, table.at(i, f));
                i += step;
            }
        }
    } else {
        // Batch independent distances but keep source access and accumulation
        // in ascending order, including the scalar tail (reader ADRs 0003 and 0004).
        const GROUP: usize = 8;
        while range.start + GROUP as i64 <= range.end {
            // All frame indices are exact binary64 integers, even at MAX_POSITION.
            let first = range.start as f64;
            let distances: [f64; GROUP] = core::array::from_fn(|j| tap_u(x, first + j as f64, m));
            for (i, f) in distances.map(|u| table.split(u)) {
                tap(range.start, table.at(i, f));
                range.start += 1;
            }
        }
        for k in range {
            // The tap range already guarantees a finite distance in [0, 16).
            let (i, f) = table.split(tap_u(x, k as f64, m));
            tap(k, table.at(i, f));
        }
    }
}

/// For m = max(1, q) and accepted positions with |x| >= 16m,
/// every distance |x - k| < 16m fits exactly on x's binary64 grid. Integers
/// lie on that grid because |x| <= 2^50. Scaling by a power of two is exact,
/// so consecutive table coordinates on each side differ by exactly 512/m.
/// Their fractional parts therefore round to the same f32. Near zero the
/// subtraction can round differently at each tap, requiring the literal loop.
#[inline]
fn table_stride(x: f64, m: f64) -> Option<usize> {
    if x.abs() < ZERO_CROSSINGS as f64 * m {
        return None;
    }
    let rate = m as u32;
    if rate.is_power_of_two() && m == f64::from(rate) { Some(PHASES >> rate.trailing_zeros()) } else { None }
}

/// One channel's output at source position `x` and rate `q` over a mono slice: [`read_frame`] with
/// [`Mono`].
#[inline]
#[must_use]
pub fn read(table: &SincTable, src: &[f32], x: f64, q: f64) -> f32 {
    let mut out = [0.0f32];
    read_frame(table, &Mono(src), x, q, &mut out);
    out[0]
}

/// Result of observing a single frame. On either fault the entire frame is unusable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub enum ReadStatus {
    /// Finite output. Check [accepts] separately to distinguish refused coordinates.
    Finite,
    /// Finite source samples produced a nonfinite output.
    ArithmeticOverflow,
    /// A requested sample was nonfinite. This takes precedence over overflow.
    InputNonfinite,
}

// Observe only actual sample calls. The flag is local to one read.
struct Observed<'a, S: ?Sized> {
    source: &'a S,
    contaminated: core::cell::Cell<bool>,
}

impl<S: Frames + ?Sized> Frames for Observed<'_, S> {
    #[inline]
    fn channels(&self) -> usize {
        self.source.channels()
    }

    #[inline]
    fn sample(&self, channel: usize, frame: i64) -> f32 {
        let value = self.source.sample(channel, frame);
        self.contaminated.set(self.contaminated.get() | !value.is_finite());
        value
    }
}

/// Perform [read_frame] once, observing even samples with zero coefficients.
/// Preserve finite lanes bit for bit and replace each nonfinite result with
/// quiet NaN (0x7fc00000). On a fault the caller decides what to write for
/// the entire frame. Invalid coordinates still produce finite silence.
/// Input magnitudes at most f32::MAX / 128 suffice to avoid overflow.
/// No allocation or second source pass.
#[inline]
pub fn read_frame_with_status<S: Frames + ?Sized>(table: &SincTable, src: &S, x: f64, q: f64, out: &mut [f32]) -> ReadStatus {
    let observed = Observed { source: src, contaminated: core::cell::Cell::new(false) };
    read_frame(table, &observed, x, q, out);
    let mut status = ReadStatus::Finite;
    for sample in out {
        if !sample.is_finite() {
            *sample = f32::from_bits(0x7fc0_0000);
            status = ReadStatus::ArithmeticOverflow;
        }
    }
    if observed.contaminated.get() { ReadStatus::InputNonfinite } else { status }
}
