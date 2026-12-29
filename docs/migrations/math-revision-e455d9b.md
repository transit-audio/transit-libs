# Numerical revision review from 9e5dd1c2 to e455d9b

This review compares `9e5dd1c21809664b7d710fb42cbfacce532022ad` with
`e455d9b140f438e921e687b5aadcd401e92bfeac`. It covers the complete
math, peak and resample subtrees. The expected result is unchanged
output bits under the [numerical contract](../architecture/numerics.md).
Keep the original pins. A hash match tests a particular input set.
The operation and dependency checks below explain why the changes
preserve results outside those samples. Unspecified NaN payloads do not
become part of the contract.

## Changes by commit

| Commit | Arithmetic review | Evidence |
| --- | --- | --- |
| `d739ccc` | FFT table construction now evaluates each distinct reduced angle once. It changes store order and removes repeated function calls. | [Every component and reuse stride](../../crates/math/fft/tests/fft_twiddles.rs) compares both precisions with the previous per-index rule for all 12 sizes and all 66 smaller-size reuse pairs. |
| `58ac84d` | Sinc preparation computes the denominator once and stops adding window terms after the rounded sum stops changing in the decreasing tail. | [Denominator bits](../../crates/audio/resample/src/table.rs), [full recurrence comparison](../../crates/audio/resample/tests/exactness.rs) and [captured table and samples](../../crates/audio/resample/tests/pins.rs). |
| `a9a1c56` | FFT traversal interleaves independent butterflies across adjacent stages. The order of operations feeding each output remains unchanged. | [98 transform pins](../../crates/math/fft/tests/fft_pinned.rs), [accuracy checks](../../crates/math/fft/tests/fft_accuracy.rs) and [textbook comparisons](../../crates/math/fft/tests/fft_textbook.rs). |
| `63ac5e0` | Only the acceptance sweep changes. Indexing replaces zipped iteration over the same equal-length arrays. Each frequency visits coefficients in the original order and uses both old components before updating either. | [Sweep decision](../../crates/audio/resample/docs/adr/0007-sweep.md) records exact agreement on 39,703,472 responses, 85,008 runs, 35 refinements and 17 named-rate records in debug and release. |

The sweep reached the first-parent history through `3124e5c`. Merge
commits introduce no additional arithmetic in these paths. The only
root manifest and lockfile change is the addition of the dependency-free
AIFF member in `2e35003`. There are no changes to these four package
manifests, their features, architecture selection, target flags or the
pinned portable backend. Portable math and peak have identical trees.
The [35 scalar pins](../../crates/math/portable/tests/tables.rs) and
[peak edge cases](../../crates/audio/peak/tests/pins.rs) stay unchanged.

## Why the bits hold

**Twiddles.** For a reduced angle index k and table transform length N,
let c and s be the original portable binary64 cosine and sine. Store
(c,s) at k, (s,c) at N/4 minus k, (-s,c) at N/4 plus k, and (-c,s)
at N/2 minus k, subject to the [endpoint rules](../../crates/math/fft/docs/adr/0004-table-symmetry.md).
At zero only the first two stores apply. This preserves positive zero
at the quarter turn. At N/8 only the first and last apply, so a rounded
sine never replaces a rounded cosine on a diagonal. Signs are applied
before the single conversion to the output precision. No recurrence,
new angle approximation or change to the portable functions is involved.

**Paired stages.** For half-width h and table stride s = N/(4h), a lane
j below h uses the four positions j, j+h, j+2h and j+3h relative to its
group. The first two butterflies use twiddle index 2js. Their sums feed
the butterfly at js and their differences feed the one at (j+h)s.
No other lane reads or writes these four locations during the pair.
These are the original indices even for oversized tables. An odd stage
count starts with the length-two pass. Bit reversal, butterfly expressions,
real packing and inverse scaling are unchanged. The new `#[inline(always)]`
on the private butterfly requests inlining. It changes neither the
expression tree nor the permitted floating-point operations. The 98
transform pins use the largest table. The separate reuse test checks
twiddle components across sizes without pinning every transform with
each possible table size. See the
[dependency derivation](../../crates/math/fft/docs/adr/0003-paired-stages.md).

**Window.** The full 60-term denominator and runtime recurrence agree at
`0x407762a20c8c7b0a`. Only the bounded window numerator can exit early.
After term k at least four, the next nonnegative term uses a multiplier
at most 16 and a divisor at least 25. Later terms cannot grow. Once a
rounded addition leaves the sum unchanged, monotonicity makes every
remaining addition a no-op, including a tie. The [window decision](../../crates/audio/resample/docs/adr/0006-window-preparation.md)
covers subnormals. Reader tap order and accumulation are untouched.
The fingerprint remains `0xf6b63835f120fa56` over little-endian binary32
values followed by deltas.

## Reproduction and consumer gate

Run the diff once and the tests in separate checkouts at both endpoints.

~~~sh
git diff 9e5dd1c2 e455d9b -- crates/math crates/audio/peak crates/audio/resample Cargo.toml Cargo.lock .cargo
cargo tree --locked -i libm
cargo test --locked -p transit-math-portable -p transit-math-fft -p transit-audio-peak -p transit-audio-resample
cargo test --locked --release -p transit-math-portable -p transit-math-fft -p transit-audio-peak -p transit-audio-resample
cargo check --workspace --lib --locked --target thumbv7em-none-eabihf
~~~

At e455d9b [Verify](https://github.com/transit-audio/transit-libs/actions/runs/52138492815)
passed Windows x64, Linux x64 and macOS ARM64 on Rust 1.90.0 and stable
1.101.0 in debug and release, with Thumb compilation only.
[Native DSP](https://github.com/transit-audio/transit-libs/actions/runs/52138496416)
also covered selected Linux ARM64 checks. These are exact-revision
candidate runs. Main reruns have separate job histories.

Use one full revision for both math packages. Verify one resolved
`libm` 0.2.16 in the consuming graph. Rerun the consumer's unchanged
scalar hashes, both sin_cos widths, constant bits, transform pins and
table fingerprint on all three native platforms before changing a pin.
Library tests cannot attest to downstream feature unification, compiler
flags, adapter behavior or consumer results. Reopen on any unexpected bit.

## Windows replay

Release tests for portable math, FFT, peak and resample ran together
with default features and the locked graph on x86_64-pc-windows-msvc.
Rust 1.90.0, 1.99.1 and 1.101.0 each passed 46 tests at `9e5dd1c2`
and 49 at `e455d9b`. Consumer adapters still require their own replay.
