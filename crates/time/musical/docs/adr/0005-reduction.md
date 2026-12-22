# 0005 · Reduce tempo factors before retime comparison

Qualification proposal for [issue 12](https://github.com/transit-audio/transit-libs/issues/12).
Keep the [exact map](0001-contract.md), [joint phase](0002-fractional.md)
and [accounting](0004-policy.md) contracts.

The sole Row constructor in PreparedMap::build stores the positive
reduced fraction returned by ratio for all three tempo encodings.
Retime preparation reads these immutable rows directly. A prime that
divides both cross products must divide both numerators or both
denominators. The two cases are disjoint because each row is reduced.
The common exponent is the minimum of the two exponents in that pair.
Thus the product of the two pairwise gcds is exactly the old gcd and
fits in either cross product. Keep the products themselves unreduced
for the phase comparison.

Compare direct wide division, narrower Euclidean steps once operands
fit and factoring the joint gcd. Keep support for numerators above
u64. All steps process fixed-size integers within a charged row. They
do not access replay limbs. No change to visits, cancellation points,
memory, prepared representation, readers or callers.

Check reduced rows and the identity against direct wide division.
Measure map and retime preparation separately. Reject regressions and
reopen if rows gain another construction path, bounds change or the
cost fails to justify the additional arithmetic.

## Selected candidate

Use direct gcd when both cross products fit u64. Otherwise factor.
On the Windows Ryzen 5 5600X builder, Rust 1.99.1 MSVC, rustc -O,
default features, always factoring increased the 96,000-row MIDI
retime median from 22.55 to 23.99 ms versus narrowing alone. The
width test retains the direct path for those inputs.

Rotate three separately compiled libraries after one warm-up, nine
rounds, CPU busy 6% before and 24% after. At 44,101 Hz use 96,000
events 60 ticks apart. For event i let j = (97i + shift) mod 15001,
shift 0 and 79 for old and new. Use MIDI 400000 + j microseconds,
5000 + j hundredths, binary64 50 + j/100 or constant binary64 120.
Time the old map and joint retime separately, excluding destruction.
Compare both prepared maps, retime and usage by debug rendering
outside timing. This comparison supplements exact reference tests.

Retime microseconds, minimum / median / median absolute deviation.

| Input | 66c0881 | Narrow only | Selected |
| --- | --- | --- | --- |
| MIDI | 27062/27136/74 | 22170/22379/119 | 22264/22495/138 |
| Hundredths | 27872/28089/203 | 22265/22390/94 | 22395/22495/81 |
| Binary64 | 53028/53153/100 | 44059/44317/142 | 36826/36999/123 |
| Constant | 20774/20901/92 | 19911/20000/68 | 20199/20281/43 |

Old map medians in the same order changed from 15375, 10865, 15380
and 8931 to 11652, 7992, 11299 and 6830 microseconds. The small
constant-rate retime gain is specific to this host.
