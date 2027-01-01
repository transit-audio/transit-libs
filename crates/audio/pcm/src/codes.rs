//! Exact signed sample codes in planar buffers.

/// A signed sample width from 4 through 32 bits, including the sign bit.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct SignedWidth(u8);

/// A conversion failure. The destination retains its original contents.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum CodeError {
    /// Packing requires at least one channel.
    NoChannels,
    /// A size calculation overflowed, a frame was incomplete, or lengths differed.
    Shape,
    /// At least one plane does not cover the requested frame range.
    Bounds,
    /// The first code outside the signed range, in frame then channel order.
    OutOfRange {
        /// Zero-based frame index in the input plane.
        frame: usize,
        /// Zero-based plane index, always zero for normalization.
        channel: usize,
    },
}

impl SignedWidth {
    /// Returns a width if `bits` is in the inclusive range 4 to 32.
    pub const fn new(bits: u8) -> Option<Self> {
        if bits >= 4 && bits <= 32 { Some(Self(bits)) } else { None }
    }

    /// Returns the number of significant bits including the sign bit.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Returns the whole bytes required to store one code.
    pub const fn bytes(self) -> usize {
        self.0.div_ceil(8) as usize
    }

    /// Returns whether the signed code fits in this width.
    pub const fn contains(self, code: i32) -> bool {
        let shift = 32 - self.0;
        code >= (i32::MIN >> shift) && code <= (i32::MAX >> shift)
    }

    /// Interleaves the planes in order, starting at frame `first`.
    ///
    /// The output length selects the number of whole frames. Each code is
    /// right-justified and sign-extended to whole bytes in little-endian order.
    /// Only the requested range is checked. An empty range may start at the
    /// end of a plane.
    ///
    /// # Errors
    ///
    /// Checks channel count, shape, bounds and code range in that order.
    /// Any error leaves `output` unchanged.
    pub fn pack_le(self, planes: &[&[i32]], first: usize, output: &mut [u8]) -> Result<(), CodeError> {
        if planes.is_empty() {
            return Err(CodeError::NoChannels);
        }
        let bytes = self.bytes();
        let stride = planes.len().checked_mul(bytes).ok_or(CodeError::Shape)?;
        if !output.len().is_multiple_of(stride) {
            return Err(CodeError::Shape);
        }
        let end = first.checked_add(output.len() / stride).ok_or(CodeError::Shape)?;
        if planes.iter().any(|plane| end > plane.len()) {
            return Err(CodeError::Bounds);
        }

        for frame in first..end {
            for (channel, plane) in planes.iter().enumerate() {
                if !self.contains(plane[frame]) {
                    return Err(CodeError::OutOfRange { frame, channel });
                }
            }
        }

        for (frame, row) in (first..end).zip(output.chunks_exact_mut(stride)) {
            for (slot, plane) in row.chunks_exact_mut(bytes).zip(planes) {
                slot.copy_from_slice(&plane[frame].to_le_bytes()[..bytes]);
            }
        }
        Ok(())
    }

    /// Converts a plane to linear amplitude by dividing each code by
    /// `2^(bits - 1)` and rounding once to binary32, nearest with ties to even.
    /// Zero maps to positive zero. The result is unclipped, so the largest
    /// 32-bit code rounds to positive one.
    ///
    /// # Errors
    ///
    /// Returns [`CodeError::Shape`] for unequal lengths or
    /// [`CodeError::OutOfRange`] for the first invalid code.
    /// Any error leaves `output` unchanged.
    pub fn normalize(self, codes: &[i32], output: &mut [f32]) -> Result<(), CodeError> {
        if codes.len() != output.len() {
            return Err(CodeError::Shape);
        }
        if let Some(frame) = codes.iter().position(|&code| !self.contains(code)) {
            return Err(CodeError::OutOfRange { frame, channel: 0 });
        }

        // Only the integer cast can round. Power-of-two scaling is exact
        // and all nonzero results are normal.
        let scale = 1.0_f32 / ((1_u32 << (self.0 - 1)) as f32);
        for (sample, &code) in output.iter_mut().zip(codes) {
            *sample = code as f32 * scale;
        }
        Ok(())
    }
}
