# 0001 · Signed little-endian samples

Planar and interleaved adapters agree on single samples. Use one fixed
byte array per direction and width. A dynamic buffer interface would
need partial-frame and length policies. Keep storage, dither, padding,
channel order and format selection with callers. No state or allocation.

For N in 16, 24 and 32, let S be 2 raised to N − 1. Decode a signed
two's complement integer k as k / S rounded once to binary32, nearest
with ties to even. Zero decodes to positive zero. Every 16- and 24-bit
code round-trips. At 32 bits adjacent codes can coincide and the maximum
can decode to +1. Encode linear amplitude x by truncating x times S
toward zero and saturating to [−S, S − 1]. NaNs and both zeros encode
as zero. Infinities saturate by sign. No rounding to nearest on write.

Test the full 16- and 24-bit code spaces and 32-bit rounding boundaries.
Use normalized amplitudes directly. Revisit before changing quantization
or supporting additional wire formats. Compare complete adapter buffers
before migrating a caller.
