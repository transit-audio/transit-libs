# 0002 · Packed 24-bit conversion

In the two Windows adapter loops, returning three bytes and copying
to a dynamically sized slice was expensive. Moving the clamp to integer
arithmetic did not fix render. Keep the encoder and its rounding rules.
Give the caller a fixed-width destination example. A second output API
would still require callers to validate buffer layout.

For capture, use the existing full-width decoder with a zero low byte.
The signed integer is then 256 times the packed code. Every such integer
has at most 24 significant bits, so conversion to binary32 is exact.
Scaling by 2⁻³¹ gives the original code times 2⁻²³, including positive
zero. This avoids separate sign extension. The external format stays
three bytes. No new dependencies, allocation, dispatch or unsafe code.

Exhaustively compare every packed code with the [contract](0001-contract.md).
Recheck complete adapter buffers and callback costs before adoption.
Revisit if compiler changes regress conversion or another layout needs
different handling.
