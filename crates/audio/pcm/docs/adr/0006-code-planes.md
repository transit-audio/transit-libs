# 0006 · Exact signed code planes

Extend [sample conversion](0001-contract.md). Lossless interchange needs
right-justified codes, including non-byte widths and bits that binary32
cannot retain. The existing amplitude encoders truncate and saturate.
Neither they nor the left-aligned checked decoder can produce this wire
representation. Keep conversion here to avoid a second arithmetic contract
in a file parser. Add no dependencies or implicit allocation.

Expose SignedWidth::new(bits: u8) -> Option<SignedWidth> for 4 through 32
inclusive. Methods bits() -> u8, bytes() -> usize (rounded up), and
contains(code: i32) -> bool are const, as is construction. Signed range is
[-2^(bits-1), 2^(bits-1)-1]. Use Copy, Clone, Debug, Eq, PartialEq for
SignedWidth and CodeError. All methods take self by value.

- pack_le(self, planes: &[&[i32]], first: usize, output: &mut [u8])
  -> Result<(), CodeError> writes exactly the requested whole frames.
  Output length determines frame count. Preserve plane order in each
  frame and sign-extend each code to the next whole byte, little endian.
  No whole-block temporary. Caller can use a small repeated output slice.
- normalize(self, codes: &[i32], output: &mut [f32]) -> Result<(), CodeError>
  converts one plane to linear amplitude. Round code / 2^(bits-1) once
  to binary32, nearest ties even. Zero is positive. No clipping. At 32 bits
  the maximum rounds to +1.0. Use no float conversion in packing.

Reject in order with CodeError::NoChannels, Shape (overflow, partial
output frame or unequal normalization lengths), Bounds (requested range
outside any plane, including an empty range past end), OutOfRange {
frame: usize, channel: usize } (first invalid code in frame then channel
order, absolute within input, channel zero for normalize). For packing,
planes need only cover the requested range. Do not examine other codes.
Refusals leave destination unchanged. All indices start at zero.

Existing APIs are unchanged. Migrate only callers that already own
integer planes. Qualify all widths against independent byte and binary64
oracles, including extrema, rounding ties, chunk boundaries and refusals.
Reopen for another representation, partial writes or different rounding.
