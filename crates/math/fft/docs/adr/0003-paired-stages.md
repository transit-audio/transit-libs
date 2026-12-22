# 0003 · Pair adjacent radix-2 stages

**Proposed for qualification** under [issue 8](https://github.com/transit-audio/transit-libs/issues/8).
Amends only the traversal rule in [0001](0001-fourier-transforms.md).

Each full stage reads and writes the entire transform. At half-width
`h`, two adjacent groups of size `2h` feed exactly one group of size
`4h`. For any offset `j < h`, the four values at that offset in the
four quarters form a closed set for these two stages. Finish both
stages on that set before advancing to the next offset. With an odd
stage count, do the length-two stage first.

For table size `N`, let `s = N / (4h)`. The first two butterflies both
use index `2js`. The second pair uses `js` and `(j+h)s`. These are the
original indices even when the caller reuses a larger table. Each result
sees the same dependency order and separate arithmetic operations.
Keep bit reversal, table generation, real packing and inverse scaling
unchanged. No additional storage, dispatch, dependency or caller migration.

The one-stage traversal is simpler. Grouping adjacent butterflies within
one stage still writes every intermediate. A different radix or shortcut
for trivial factors could change rounding or signed zeros. The paired
traversal risks register pressure and slower small transforms.

Compare against the preceding traversal with the same tables. Require
the pinned matrix, independent DFT bounds, oversized tables, allocation
and error checks. Measure both precisions, directions and transform
families on native hosts. Reopen for a regression, any changed result
bit outside the NaN policy, or a change to table indexing or arithmetic.

## First qualification run

On Windows x86-64 MSVC, Ryzen 5 5600X, Rust 1.99.1, default features,
build the `fft` bench separately at 66c0881 and with paired stages.
Run baseline, paired, paired, baseline with five repeats per row.
CPU load samples were 6, 16, 9, 17 and 9 percent. Across 32 cases the
ratio of the sums of the two medians ranged from 0.730 to 0.831.
For 4,096-point f32 complex forward including copy, minimum / median /
median absolute deviation in microseconds were 47.445 / 47.539 / 0.048
and 47.861 / 48.445 / 0.067 before, 37.172 / 37.552 / 0.379 and
37.708 / 37.887 / 0.108 after. Real forward medians went from
21.542 and 21.711 to 16.680 and 16.714. These results cover one host.
