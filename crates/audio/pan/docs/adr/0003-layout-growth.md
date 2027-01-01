# 0003 · Layout growth and headroom guarantees

## Evolution

Future renderers can add positions in a table indexed by speaker role.
They may also need new layouts. Closed enums and a public fixed-length
inventory would make each addition a breaking change. Mark Speaker and
Layout non-exhaustive before adoption. Match unknown variants explicitly
or provide a fallback. Iterate the Layout::ALL slice by reference.
Append new variants and inventory entries only. Preserve existing
discriminants and channel order. Casts are not a file encoding.
Attenuation stays closed because another law requires numerical review.

MAX_CHANNELS is 16, including LFE and heights. Matrix copies include
the inactive rows and columns as positive zero. Enlarging this array
would break consumers. Reopen the representation before adding any
layout that requires a wider table.

## Bounds

Use the sum of absolute coefficients as the unit-input peak bound, so
opposing coefficient signs cannot cancel in the bound. The current
nonnegative matrices attain it with equal in-phase inputs. The stored
values 0, 1/2, the binary32 approximation to 1/√2 and 1 are multiples
of 2⁻²⁴. Their squares are multiples of 2⁻⁴⁸. At most 16 terms of size
at most one sum exactly in binary64 in both cases. The portable square
root rounds the exact power sum once to nearest binary64. The result
is an RMS gain for uncorrelated signals of equal RMS, never a peak limit.

Across 729 conversions the maxima occur on 9.0.6 and 9.1.6 to mono.
For h equal to the stored surround coefficient they are 6 + 4h
(8.828427076339722 coherent) and √(3.5 + 4h²) rounded to binary64
(2.3452078653166155 RMS). Test every row against the column oracle.
Revisit the exactness argument before changing the coefficient set,
width or accumulation precision. These bounds cover the stored table,
not rounding in the consumer's audio accumulation.
