# Fractional musical time qualification

[Decision 0017](../adr/0017-fractional-time.md) extends the
[study](fractional-time.md). See the [package contract](../../crates/time/musical/docs/adr/0002-fractional.md)
for limits and failure behavior. No new dependencies. The implementation
uses the local study, derived integer identities and existing crate code.
External timing literature and application observations are evidence
for the requirements. No application code is imported.

## Exact decisions

The shared signed affine kernel keeps a 70-bit fractional grid and the
original 96-bit preparation filter. The whole-unit projections extract
the same half-threshold code directly from the phase, avoiding two
extra wide divisions per integer conversion. The integer-only oracle
and fractional checks run separately. Integer adoption can stay pinned
independently. Keep [both downstream gates](musical-time-review.md#downstream-acceptance)
open until the actual consumers and controls pass.

* Live continuation composes the old inverse quotient and **remainder**
  with the new forward segment. A change belongs to the new segment.
  No paired table or callback allocation. Signed split ingress and even
  phase certificates resolve the live frame limit as specified in the
  contract. A view is for fractional use. A follower can compare its
  own binary64 estimate to a pulse view. Only exact eligibility decides
  whether a mapped change has crossed an integer frame.
* For a stored integer frame x the ingress is exact, so 102 half-grid
  units enclose the live estimate's 50.75-grid-unit error. Only an
  uncertain range or tie requires replay. For segment origins (Ta,A)
  and (Tb,B), slopes pa/qa and pb/qb and half threshold h/2, the
  [native comparison](../../crates/time/musical/src/exact.rs) decides
  the sign of

      2 pb [qa (x−A) + pa (Ta−Tb)] + pa qb (2B−h).

  Clear the common denominator of the two sums of duration remainders.
  Stream signed base-2^32 digits through the expression. Truncating
  carries toward zero bounds each digit strictly below the radix. The
  highest nonzero digit fixes the sign. A stage multiplies a digit by
  at most a 71-bit coefficient, so products and carries fit i128.
  Twelve terminal zeros flush four stages at three digits each.
* A bulk edit prepares once at the union of starts. At a shared musical
  coordinate let A and B now denote the exact two frames at that knot.
  Set x = floor(A), y = floor(B), p = pb qa and q = pa qb. The needed
  quantity is z = 2q(B−y)−2p(A−x). An origin representative errs by
  at most 1/(4G qa) and 1/(4G qb), respectively. The uncertainty in
  2G z is thus bounded by pa+pb, strictly below G for the supported
  rates. After cancelling gcd(p,q), only its multiples need exact
  resolution in z. This avoids replaying irrelevant thresholds. For an
  uncertain multiple subtract it times the common denominator in the
  same signed comparison, using two 64-bit pieces delayed by two
  radix digits. Each prefix advances at most once per duration.
* Store the resulting threshold at ceil(A). Rebasing can add 4p to
  the phase. With p,q below 2^123 the intermediate is below 4p+8q,
  within i128. The final search chooses the last eligible segment.
  Stop the union once either map passes the frame domain. If the target
  leaves first, reject source frames starting at that knot's ceiling.
  Since the underlying map is increasing and signed nearest is monotone,
  successful placements can coincide but cannot invert.

## Resource evidence

These measurements describe the original [fractional contract](../../crates/time/musical/docs/adr/0002-fractional.md).
[Explicit caller limits](../../crates/time/musical/docs/adr/0004-policy.md)
supersede the historical ceilings. The study now supplies visit allowances
to exercise refusal. Run `python tools/fraction-study/run.py` for observed
poll intervals, including preflight and the final gap before return.
Timings include instrumentation and scheduling. No deadline is implied.

Windows x86-64, Ryzen 9 5900X, Rust 1.99.1, release with overflow checks.
Load before and after the production run was 65% and 57%. Timings
include scheduling noise. They cannot establish callback deadlines.

| Workload | Measured cost |
| --- | --- |
| Prepare and retire 128 starts | 18.7 µs mean over 1,000, 8,192 retained bytes |
| Prepare and retire 98,304 alternating starts | 8.76 / 9.30 / 10.54 ms min / median / max of nine |
| Live continuation at full cap | 929 / 1,212 / 1,931 ns batch averages, largest individual 388,800 ns |
| 128 starts each, prepare bulk | 168 µs, 20,400 retained bytes |
| 98,304 starts each, prepare bulk | 177.6 ms, 15,728,560 retained bytes |
| 128 starts each, bulk calls | 50 / 63 / 70 ns per position |
| Full union, bulk calls | 96 / 102 / 115 ns per position |
| 10,000 isolated ordinary queries, 128 starts each | 178 ns average, zero allocations |
| Reversed 128-rate prefixes at an exact half | 475 µs, 5,160 bytes of temporary allocation |
| Reversed 512-rate prefixes at an exact half | 4.73 ms, 20,424 bytes of temporary allocation |

Live read measurements cover 101 batches of 1,024 calls. Bulk times
cover nine passes of 100,000 ordered positions including a monotonicity
check and every thousandth cross-check against isolated placement.
Instrumented read and bulk lookup loops had zero allocator traffic.

The storage cap of 98,304 starts admits the 96,000-duration witness
within 6 MiB of rows. The witness still ends at exactly 549,758,013,888.
Keep the map replay cap from the original proof, allowing every input
within the old 10,001-start limit. The 98,303-start adversarial map
hit that cap in 1.61 s. A 9,999-start complementary control succeeded.
Do not use that preparation allowance for a synchronous cursor lookup.
With it, a reversed 10,000-rate tie took over two seconds. The isolated
budget admits the 512-rate control and stopped the 10,000-rate case
after 6.21 ms and 24 KiB. Bulk preparation amortizes a 16-fold larger
visit allowance across an edit. It stopped the corresponding difficult
10,000-rate edit in 125 ms. These choices bound work and scratch,
not time or the number of valid sessions. Cache successful isolated
answers using both revision identities and the frame where appropriate.

## Verification

Run with the repository toolchain, Python 3.12 and the locked counter.

~~~sh
cargo fetch --locked
cargo test --locked -p transit-time-musical
cargo test --locked -p transit-time-musical --release
python tools/tempo-study/run.py --production
python tools/fraction-study/run.py
python tools/fraction-study/capacity.py
~~~

The [runner](../../tools/fraction-study/run.py) copies production sources
unchanged into a temporary package and appends a private test module.
The duplicate experimental kernel has been retired. The
[oracle](../../tools/fraction-study/oracle.py) checks exact rational
answers before the cross-build digest. The 51,184 joint reference points
include fractional inputs for the mathematical kernel. Only stored
integer inputs call both public exact placement APIs. The pulse view
is independently checked against rational conversion to nearest-even
binary64. Signed cancellation, nonfinite inputs, negative pre-count,
redundant splits, exact and near ties, coalesced starts, both range
limits and refusal to publish partial work are regression cases.
The separate Python capacity experiment preserves earlier design
counterexamples. Its scratch model is not used by the crate.
