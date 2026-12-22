# 0002 · Divide signed positions before multiplying

Proposed for [qualification](https://github.com/transit-audio/transit-libs/issues/13)
under the [signed boundary contract](0001-boundaries.md).

The direct formula uses wide integer division. For positive divisor b,
split a signed position x into q b + r with 0 ≤ r < b. Scaling by a/b
gives q a plus r a / b. Floor the latter for frame lookup. For sample
placement add b − 1 to its numerator before integer division. Neither
operation negates the signed minimum. Keep q a and the final sum in
i128 through checked narrowing, including when the rounded start falls
outside the timeline.

The factors are N ≤ 120,000 and Hz D ≤ 768,768,000 in either order.
Even with the ceiling adjustment the residual numerator is below 2^47.
Both divisors are positive. The wide product is below 2^94 in magnitude.
These bounds depend on the rate set and input validation in 0001.

The direct formula is simpler and may be faster on some targets. Test
the exact interval inequalities at both signed limits, adjacent frames,
divisor multiples and invalid rates. Compare the full label round trip
with the preceding revision. Retain only if the improvement warrants
two narrower divisions. Reopen on regression or any rate change.
No change to labels, dependencies, allocation or caller code.

## Windows qualification

On Windows x86-64 MSVC, Ryzen 5 5600X, Rust 1.99.1 with default features,
run `cargo bench -p transit-time-timecode --bench conversion` binaries
from 66c0881 and this revision in original, split, split, original order.
CPU load samples were 4, 23, 10, 8 and 8 percent. Each cell gives
minimum / median / MAD in ns per full round trip over seven batches
of a million signed positions at 48,000 Hz. Label code is unchanged.

| Rate | Original 1 | Split 1 | Split 2 | Original 2 |
| --- | --- | --- | --- | --- |
| 24 | 48.36/48.65/0.21 | 26.93/27.11/0.06 | 27.02/27.35/0.21 | 46.62/47.03/0.10 |
| 29.97 drop | 48.49/48.82/0.17 | 26.82/26.85/0.03 | 26.70/26.82/0.08 | 46.72/47.20/0.16 |
| 59.94 drop | 48.53/48.77/0.10 | 26.78/27.06/0.17 | 26.68/26.79/0.09 | 46.68/47.07/0.14 |
