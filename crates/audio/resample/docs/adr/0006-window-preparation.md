# 0006 · Stop summing an unchanged Kaiser window

**Proposed for qualification.** Amends the evaluation cost of the
[60-term definition](0001-reader.md) for kernel inputs only.

Each of 8176 noninteger table points evaluates the same denominator.
Compute it once as a binary64 constant with the full recurrence. Keep
the public Bessel function on all 60 terms for arbitrary arguments.
Share that recurrence with the bounded numerator, retaining the original
multiply, division and ascending additions.

For the kernel, the squared half-argument lies in [0, 16]. Once term
k ≥ 4 adds nothing to the rounded sum, every subsequent term is at
most the current term. The next divisor is at least 25. Multiplication
by at most 16 is bounded by exact power-of-two scaling, and division by
at least 25 cannot round above the old nonnegative term, even for
subnormals. All terms stay finite in this domain. By monotonicity of
rounded addition, every remaining addition to that same sum rounds to
itself. This also covers a tie that rounded back to the sum.

A fixed shorter series or a tolerance would require a new error budget.
Shipping a static table would change the storage model. Keep the reader,
table format, allocation and caller API unchanged. Compare every value
and delta bit with full evaluation, check off-grid kernel inputs and run
the response and allocation tests. Measure setup separately from reads.
No migration is needed. Reopen if the argument bound, recurrence, floating
environment or bit contract changes, or setup gains fail to reproduce.

## Windows setup measurements

On a Ryzen 5 5600X, x86-64 MSVC with default features and rustc -O,
rotate the four variants over 20 batches of five preparations each.
Times in microseconds are minimum / median / median absolute deviation.
Input storage is reused. CPU load samples ranged from 4% to 18%.

| Rust | Original | Constant only | Early stop only | Both |
| --- | --- | --- | --- | --- |
| 1.90.0 | 2617/2623/3 | 1467/1471/2 | 1851/1854/2 | 389/390/0.4 |
| 1.99.1 | 2592/2595/3 | 1446/1448/2 | 1851/1855/4 | 379/380/0.7 |
| 1.100.0 | 2593/2596/4 | 1446/1464/16 | 1851/1860/8 | 379/380/0.7 |

The isolated table modules used the original at 66c0881 and the same
portable math library. All four variants matched every value and delta
bit. The combined kernel matched the original at i/4096 for every
integer i from −65536 through 65536. These measurements cover one-time
preparation only. No change to per-sample throughput is claimed.
