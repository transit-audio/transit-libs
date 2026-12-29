/// Order of bytes within one word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteOrder {
    Little,
    Big,
}

/// Integer precision occupies the high bits. Low padding must be zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Encoding {
    Signed8 { valid_bits: u8 },
    Offset8 { valid_bits: u8 },
    Signed16 { order: ByteOrder, valid_bits: u8 },
    Signed24 { order: ByteOrder, valid_bits: u8 },
    Signed32 { order: ByteOrder, valid_bits: u8 },
    Float32(ByteOrder),
    Float64(ByteOrder),
}

/// Observations for one channel of one committed span. Zero examined means
/// unexamined. Absent positions exclude events only within that span.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct ChannelReport {
    /// Number of delivered frames examined.
    pub examined: u64,
    /// NaNs and infinities before conversion.
    pub source_nonfinite: u64,
    /// Finite absolute source values strictly greater than one.
    pub finite_over_one: u64,
    /// Largest finite source magnitude, absent exactly when none was finite.
    pub max_finite: Option<f64>,
    /// First absolute frame containing a NaN or infinity.
    pub first_nonfinite_frame: Option<u64>,
    /// First absolute frame containing a finite magnitude greater than one.
    pub first_over_one_frame: Option<u64>,
    /// Finite doubles rounded to infinity. None until narrowing is performed.
    /// A subset of finite_over_one. For f64::MAX both increase by one.
    pub narrowing_overflow: Option<u64>,
}

impl ChannelReport {
    /// Include one source sample before any narrowing, in increasing frame order.
    /// Use a fresh report per span. This does not record a narrowing operation.
    /// A span with distinct u64 frame positions and representable exclusive
    /// end cannot saturate the counters.
    #[inline]
    pub fn observe_source(&mut self, frame: u64, value: f64) {
        self.examined = self.examined.saturating_add(1);
        if !value.is_finite() {
            self.source_nonfinite = self.source_nonfinite.saturating_add(1);
            self.first_nonfinite_frame.get_or_insert(frame);
        } else {
            let magnitude = value.abs();
            self.max_finite = Some(self.max_finite.unwrap_or(0.).max(magnitude));
            if magnitude > 1. {
                self.finite_over_one = self.finite_over_one.saturating_add(1);
                self.first_over_one_frame.get_or_insert(frame);
            }
        }
    }
}

/// Preflight errors leave reports and output untouched. Only Padding commits a prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DecodeError {
    InvalidPrecision,
    InvalidChannels,
    ReportLength,
    StrideOverflow,
    PartialFrame,
    OutputTooShort,
    FrameOverflow,
    /// First nonzero low padding in file order, with zero-based channel.
    Padding {
        delivered: usize,
        frame: u64,
        channel: usize,
    },
}

/// Decode to interleaved f32 with one report per channel. No allocation.
/// Existing reports are overwritten even on empty success. An empty or stale
/// report cannot establish cleanliness. Return the complete frame count.
/// Stop at the first padding error. Leave the rejected frame and tail untouched.
/// Restart only at known boundaries, advancing first_frame by delivered frames.
///
/// Binary32 words are preserved. Binary64 and integers above 24 bits of
/// precision can lose information. Use nearest-even and gradual underflow.
/// NaN payloads are unspecified after narrowing. Preserve raw data for archives.
///
/// ```
/// use transit_audio_pcm::{ChannelReport,Encoding,decode_interleaved};
/// let mut reports=[ChannelReport::default()];
/// let mut out=[0.];
/// let format=Encoding::Offset8{valid_bits:8};
/// assert_eq!(decode_interleaved(&[0],format,1,0,&mut out,&mut reports),Ok(1));
/// assert_eq!(out,[-1.]);
/// ```
pub fn decode_interleaved(
    input: &[u8],
    format: Encoding,
    channels: usize,
    first_frame: u64,
    output: &mut [f32],
    reports: &mut [ChannelReport],
) -> Result<usize, DecodeError> {
    use DecodeError::*;
    use Encoding::*;
    let (width, valid, order) = match format {
        Signed8 { valid_bits } | Offset8 { valid_bits } => (1, valid_bits, ByteOrder::Little),
        Signed16 { order, valid_bits } => (2, valid_bits, order),
        Signed24 { order, valid_bits } => (3, valid_bits, order),
        Signed32 { order, valid_bits } => (4, valid_bits, order),
        Float32(order) => (4, 32, order),
        Float64(order) => (8, 64, order),
    };
    let bits = width * 8;
    if valid == 0 || valid > bits {
        return Err(InvalidPrecision);
    }
    if channels == 0 {
        return Err(InvalidChannels);
    }
    if reports.len() != channels {
        return Err(ReportLength);
    }
    let width = usize::from(width);
    let stride = channels.checked_mul(width).ok_or(StrideOverflow)?;
    if !input.len().is_multiple_of(stride) {
        return Err(PartialFrame);
    }
    let count = input.len() / stride;
    if output.len() < input.len() / width {
        return Err(OutputTooShort);
    }
    first_frame.checked_add(count as u64).ok_or(FrameOverflow)?;
    reports.fill(ChannelReport::default());
    let shift = bits - valid;
    let mask = (1_u32 << shift) - 1;
    let mut span = Span { first_frame, reports, output };
    match format {
        Signed8 { .. } => span.decode::<1>(input, mask, |[a]| u64::from(a), signed::<8>),
        Offset8 { .. } => span.decode::<1>(input, mask, |[a]| u64::from(a ^ 128), signed::<8>),
        Signed16 { .. } => span.decode::<2>(
            input,
            mask,
            |b| {
                u64::from(match order {
                    ByteOrder::Big => u16::from_be_bytes(b),
                    ByteOrder::Little => u16::from_le_bytes(b),
                })
            },
            signed::<16>,
        ),
        Signed24 { .. } => span.decode::<3>(
            input,
            mask,
            |[a, b, c]| {
                u64::from(match order {
                    ByteOrder::Big => u32::from_be_bytes([0, a, b, c]),
                    ByteOrder::Little => u32::from_le_bytes([a, b, c, 0]),
                })
            },
            signed::<24>,
        ),
        Signed32 { .. } => span.decode::<4>(
            input,
            mask,
            |b| {
                u64::from(match order {
                    ByteOrder::Big => u32::from_be_bytes(b),
                    ByteOrder::Little => u32::from_le_bytes(b),
                })
            },
            signed::<32>,
        ),
        Float32(_) => span.decode::<4>(
            input,
            0,
            |b| {
                u64::from(match order {
                    ByteOrder::Big => u32::from_be_bytes(b),
                    ByteOrder::Little => u32::from_le_bytes(b),
                })
            },
            |raw, _| {
                let value = f32::from_bits(raw as u32);
                (if value.is_finite() { f64::from(value) } else { f64::NAN }, value)
            },
        ),
        Float64(_) => span.decode::<8>(
            input,
            0,
            |b| match order {
                ByteOrder::Big => u64::from_be_bytes(b),
                ByteOrder::Little => u64::from_le_bytes(b),
            },
            |raw, r| {
                let value = f64::from_bits(raw);
                let sample = value as f32;
                *r.narrowing_overflow.get_or_insert(0) += u64::from(value.is_finite() && sample.is_infinite());
                (value, sample)
            },
        ),
    }?;
    Ok(count)
}

fn signed<const BITS: u32>(raw: u64, _: &mut ChannelReport) -> (f64, f32) {
    let code = ((raw as i32) << (32 - BITS)) >> (32 - BITS);
    let value = f64::from(code) / f64::from(1_u32 << (BITS - 1));
    (value, value as f32)
}

struct Span<'a> {
    first_frame: u64,
    reports: &'a mut [ChannelReport],
    output: &'a mut [f32],
}

impl Span<'_> {
    fn decode<const N: usize>(
        &mut self,
        input: &[u8],
        mask: u32,
        word: impl Fn([u8; N]) -> u64,
        convert: impl Fn(u64, &mut ChannelReport) -> (f64, f32),
    ) -> Result<(), DecodeError> {
        let channels = self.reports.len();
        let frames = input.as_chunks::<N>().0.chunks_exact(channels);
        for (delivered, (src, dst)) in frames.zip(self.output.chunks_exact_mut(channels)).enumerate() {
            let frame = self.first_frame + delivered as u64;
            if mask != 0
                && let Some(channel) = src.iter().position(|b| word(*b) as u32 & mask != 0)
            {
                return Err(DecodeError::Padding { delivered, frame, channel });
            }
            for ((bytes, slot), report) in src.iter().zip(dst).zip(&mut *self.reports) {
                let (source, sample) = convert(word(*bytes), report);
                report.observe_source(frame, source);
                *slot = sample;
            }
        }
        Ok(())
    }
}
