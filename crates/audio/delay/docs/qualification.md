# G1 qualification provenance

## Authorship and isolation

The material was authored independently for the qualification role from the three supplied documents named author.md, qualification.md and profile.md.

The permitted information consisted of the task description, the isolation instructions and the single-channel sample history profile.

The original independent material was authored without reviewed public declarations, inherited subject implementation, project discussion, other authors' work, existing test suites, benchmark results or third-party reference material.

A subsequent coordination message supplied only the reviewed declarations of Error and History for binding. No implementation or subject outputs were supplied. The independent chronological reference, exact mathematical accuracy oracle and fixtures remain unchanged.

No tools, commands, external access, delegation, filesystem reads or filesystem writes were used.

No build, execution, measurement or verification claim is made.

The coordinator is responsible for recording the returned literal material and its digests. No digest was calculated by the author.

## Deliverables

| File | Purpose |
| --- | --- |
| provisional_adapter.rs | Sole binding boundary for the subject |
| reference_model.rs | Chronological state and ordered arithmetic oracle |
| fixtures.rs | Reproducible boundary and numerical inputs |
| exact_accuracy.rs | Exact mathematical error comparison |
| qualification.rs | Integration test entry point |
| sample_benchmark.rs | Separate benchmark and equivalence entry point |
| provenance.md | Assumptions, derivations and qualification limits |

All Rust source is intended for stable Rust 2024 with compiler version 1.90 or newer.

The subject is imported as transit_audio_delay. The qualification harness uses the Rust standard library and requires no additional dependency.

## Reviewed binding

The integration adapter imports History and Error from transit_audio_delay.

The previously assigned filename provisional_adapter.rs is retained for compatibility with both independent integration entry points.

The adapter contains only the borrowed subject and forwards construction, reset, advance, integer reads and linear reads to the reviewed public declarations.

It preserves the original Error values and all successful binary32 return values.

The adapter supplies no validation, error conversion, history emulation, numerical calculation or test-owned capacity field.

The adapter forwards the public capacity query without synthesizing a result.

Expected capacity comes from the independently configured storage length, chronological reference or benchmark reference.

Capacity behavior is observed through successful reads of every required age, rejection immediately beyond the configured bound, retention of the oldest sample, discard timing and reset followed by refill.

The benchmark explicitly receives its intended oldest tap age from the benchmark configuration.

Empty construction is checked against Error::EmptyStorage.

Invalid integer ages and invalid ages paired with otherwise valid fractions are checked against Error::InvalidAge.

Invalid fractions at ages with an available adjacent sample are checked against Error::InvalidFraction.

The revised binding checks integer age first, fractional control second
and neighbor availability last. An unavailable older neighbor for an
interior phase requires InvalidAge. A non-exhaustive error type does
not permit accepting an unrelated failure.

## Source placement

The two integration tests have separate entry points.

Each entry point imports shared helper modules through explicit relative paths.

The package uses tests/pins.rs for qualification.rs, tests/sample_benchmark.rs for the block comparison and tests/oracle for shared modules. The coordinator adjusted module paths and formatting.

The benchmark uses an ignored test for timing so that stable Rust can execute the experiment without an external benchmarking crate or an unstable benchmark feature.

Its separate unignored test checks equivalence.

## Chronological reference

The reference owns a test-only sequence of binary32 representations in chronological order.

Construction fills every logical age with positive zero.

An advance shifts the chronological sequence toward its oldest end and replaces its final element with the new input bits.

For a window of length N, integer age k reads chronological position N minus k.

The representation avoids dependence on a particular subject cursor, wrap calculation, startup counter or physical layout.

The model intentionally spends linear work on advance and reset. Its allocations and complexity belong only to the test harness.

The model accepts zero fractions by direct integer access. This includes both zero signs.

It rejects invalid ages before adjacent indexing. It rejects nonzero fractions at the oldest age.

The interior arithmetic oracle evaluates the prescribed binary32 subtraction, two separate products and addition in separate expressions.

Interior NaNs are compared by classification. Every other interior result is compared by binary32 representation.

Integer and zero-fraction results are always compared by representation, including signaling and quiet NaN encodings.

A subset of literal numerical expectations supplements the expression-based parity oracle.

The sample-time tests also use an append-only stream with direct time indexing. Those checks are independent of the chronological model's shifting operation.

## Independent mathematical accuracy

The accuracy tests use exact integer comparisons. They do not use the ordered floating-point parity result as an expected value.

Let q equal 2^-149.

Every finite binary32 value can be expressed as a signed integer multiple of q.

For a subnormal or zero with fraction field p, the unsigned integer coefficient is p and the shift is zero.

For a normal value with stored exponent e and fraction field p, the coefficient is 2^23 plus p and the shift is e minus one.

The decoded magnitude is therefore the coefficient multiplied by 2^shift and by q.

This also covers the smallest normal with shift zero.

Write a, b, f and y for the two samples, fraction and observed result.

The real signed error is exactly

    y - ((1-f)a + fb)
    = y - a + fa - fb.

Multiplying by 2^298 converts every term into an integer.

For a decoded sample term, the scaled shift is its decoded shift plus 149.

For a product, the scaled shift is the sum of the decoded shifts.

Each decoded coefficient has at most 24 bits. The product of two coefficients fits in 48 bits and is calculated in a u64.

The implementation accumulates positive and negative contributions separately using eight little-endian u64 limbs.

For the required finite domain, the sample magnitude cannot exceed binary32 representation 0x7effffff.

The fraction has positive representation below 0x3f800000.

The result is independently required to be finite. Even an erroneous finite result as large as the largest binary32 magnitude fits the accumulator.

A finite binary32 value has magnitude below 2^128. A positive interior fraction is below one. Each scaled sample or sample-times-fraction term therefore has magnitude below 2^426.

Four such terms have total absolute magnitude below 2^428.

The tolerance has smaller magnitude than that total capacity. Eight limbs supply 512 bits, leaving room for the comparison additions.

The accumulator checks carry propagation and refuses to discard nonzero overflow.

The profile's bound is

    4 * 2^-24 * M + 2^-148
    = 2^-22 * M + 2^-148.

After multiplication by 2^298, the first term uses the decoded magnitude coefficient with an additional shift of 127. The constant term becomes 2^150.

The maximum magnitude M is determined from the larger sign-cleared binary32 encoding of the two finite neighbors.

Let P and D be the nonnegative accumulated positive and negative contributions. Let B be the exact scaled bound.

The absolute error requirement is equivalent to both of the following integer inequalities.

    P <= D + B
    D <= P + B

The oracle compares these inequalities directly.

It avoids floating-point rounding of the mathematical target, subtraction of nearly equal floating-point quantities, approximate tolerances and cancellation losses in a wider floating-point oracle.

The numerical acceptance comparison is exact for each supplied binary32 tuple. Coverage of the tuple space is finite.

Oracle-specific tests examine limb carries, comparisons, decoded exponent boundaries, the absolute error floor, a unit-scale tolerance, cancellation, half-unit subnormal targets and the upper applicability boundary.

These oracle tests are authored checks and have not been executed.

## Parity and accuracy are separate requirements

Parity tests require the prescribed ordered binary32 result.

Accuracy tests require a finite result inside the exact real-target error interval when the neighbors meet the magnitude limit.

The accuracy tests obtain the observed subject result directly. Their expected tolerance does not depend on the parity oracle.

A result may satisfy the accuracy interval while violating the ordered arithmetic requirement.

Conversely, ordered parity outside the finite accuracy domain makes no assertion about a finite result.

The smallest positive subnormal paired with itself at one half illustrates the distinction. Each product is exactly halfway between zero and the smallest positive subnormal. Ties-to-even rounds both products to positive zero. The ordered result is zero while the exact real target remains the smallest positive subnormal.

The literal fixture with two samples equal to three minimum subnormal units exercises the opposite rounding direction. Each half product rounds to two minimum subnormal units. The ordered sum is four minimum subnormal units.

## Fixture design

The deterministic bit fixtures cover positive and negative zero, minimum subnormals, the transition to normal values, ordinary values, nearby representable values, half the maximum finite magnitude, larger finite samples, infinities and several NaN encodings.

The fraction fixtures include both zero signs, minimum subnormals, the smallest normal fraction, values around the rounding boundary of one minus f, fractions near one half and the largest representable interior fraction.

Invalid fractions include negative subnormals, other negatives, exactly one, values above one, infinities and positive and negative NaNs.

Invalid ages include zero, ages just beyond capacity and the two greatest usize values.

Every invalid-age fixture is generated for a small known test capacity, so adding one and two to that capacity is representable.

Generated sequences use a deterministic unsigned shift-and-exclusive-or recurrence. Seeds are embedded in the test source.

The generated sequence is only a source of repeatable bit variation. No statistical distribution or randomness guarantee is assumed.

The bounded sample generator limits unsigned magnitudes to representations through 0x7effffff inclusive.

The generated interior fraction helper produces representations from 1 through 0x3f7fffff inclusive.

## State coverage

The integration cases cover the following behaviors.

- Empty storage rejection.
- Singleton capacity and arbitrary input bits.
- Positive-zero startup despite deliberately contaminated storage.
- Reads before and immediately after advance.
- Retention of the oldest logical slot.
- Repeated wrap at power-of-two and irregular capacities.
- Direct integer and signed-zero-fraction bit preservation.
- Fractional reads reaching the startup silence boundary.
- Reset during startup, after filling and after wrap.
- Repeated reset and subsequent refill.
- Rejection at invalid ages and fractions.
- Rejection without visible changes to history or subsequent advances.
- Multiple unordered reads between advances.
- Adjacent pairs across logical wrap.
- Directed and generated ordered arithmetic parity.
- Mathematical accuracy through subnormals and cancellation.
- Long deterministic traces and larger windows.

The largest explicit ordinary qualification capacity is 16411 samples. The benchmark adds capacities through 65537 samples.

## Benchmark interpretation

The profile does not specify a benchmark tap age, timing framework, iteration count, machine configuration or exact representation of a two-copy reference.

The benchmark uses the oldest integer tap before each advance. This is a delay of exactly N samples in the pre-advance convention.

For every input frame, the subject path reads age N and advances once.

The reference owns an initially silent history and divides processing into contiguous spans ending at physical wrap or the end of the supplied block.

For each span, the first copy transfers the outgoing history samples to the output. The second copy transfers incoming samples to the same history region.

Blocks longer than capacity repeat these two copies for every required span. This preserves the behavior when newly inserted samples become eligible for output within the same block.

The reference is benchmark-only test code.

The frame counts are 64, 512 and 4096.

The benchmark includes singleton, small and large power-of-two, and irregular capacities. Some capacities are below, equal to and above the frame count.

The equivalence checks include startup, a prefix ending immediately before a logical wrap and a prefix extending beyond one full capacity.

Every output is checked by bits. Final logical history is checked by age. Selected intermediate histories are also checked.

An independent chronological input stream supplies a third expected value for outputs and history, reducing reliance on agreement between two implementations.

The timed experiment uses an initial prefix of N minus one samples. The next frame reaches the wrap boundary for capacities above one.

Both paths receive the same deterministic input stream and initial logical state.

Construction, input preparation, allocation, initial prefix processing and correctness checks occur outside the measured region.

Each measured path processes the same number of complete blocks. The intended sample count per trial is 262144.

A preliminary trial is discarded. Eight retained trials alternate execution order. The report gives minimum, lower quartile, median and upper quartile in nanoseconds per frame.

Compute ratios per pair before summarizing them. Divide sample-loop time by two-copy time. Zero reference duration is reported as unresolved.

The source uses standard-library timing and black-box barriers. Measurement precision and optimizer behavior remain dependent on the execution environment.

A slower loop blocks adoption for block compensation. Qualify other consumers separately.

The oldest-tap throughput comparison does not characterize fractional reads, arbitrary tap changes, reset latency or every possible client workload.

## Qualification limitations

The binding uses the reviewed public declarations. The qualification author did not execute it. See the coordinator measurements below.

Source-level separation of floating-point operations does not independently establish the generated instructions on every target. Shared compiler or floating-point environment behavior may affect both parity paths.

The exact integer accuracy oracle consumes the observed binary32 representation without reproducing the ordered floating-point operations. It cannot establish that the subject used a particular instruction sequence.

The floating-point environment is assumed to satisfy the profile during numerical testing. This safe portable harness does not inspect or alter processor floating-point control registers.

The tests cannot establish the absence of a physically unnecessary adjacent read when that read has no observable effect.

The tests cannot establish allocation freedom, bounded rejection representation, the absence of formatting, exclusive borrowing internals, the absence of locks or global state, constant auxiliary storage or asymptotic complexity by observation alone.

Long traces exercise repeated wrap. They cannot establish behavior after all possible elapsed-input counts or prove the absence of eventual counter overflow.

Finite capacity samples cannot establish support for every representable nonempty slice length.

Generated and directed numerical cases cannot exhaust all binary32 tuples or all possible histories.

The exact integer error comparison gives a rigorous decision on each tested eligible tuple. It is not a universal proof of the subject's numerical accuracy.

The benchmark's reference uses contiguous span copies and owns allocated test storage. No external subject storage layout is assumed.

Timing results would remain sensitive to compilation settings, processor state, scheduler interference, cache behavior, target architecture, memory placement and timer resolution.

No benchmark results, pass counts, coverage percentages, measured performance claims or certification conclusions are supplied.

## Binding revision record

The reviewed declaration revision replaces the adapter and updates integration test and benchmark call sites.

The chronological reference model, deterministic fixtures and independent exact accuracy arithmetic are unchanged.

The revision preserves the original state, parity, accuracy, exception, reset, wrap and benchmark coverage.

It additionally checks rejection classifications where the supplied interface and numerical profile determine the relevant error category.

No subject implementation, subject outputs, execution results or measured performance data were accessed.

No tools, commands, external access, file operations or delegation were used for this revision.

## Coordinator measurements

Initial revision before the cross-crate inline annotations.

Run the timing experiment separately from correctness checks.

~~~sh
cargo test -p transit-audio-delay --release --locked --test sample_benchmark -- --ignored --nocapture --test-threads=1
~~~

Windows x64 MSVC, Ryzen 9 5900X, logical CPU 16, Rust 1.99.1, workspace
release profile, default features. Five separate process runs, eight timed
pairs per case per run. Each column reports the median of the five
per-process medians. Ratios use paired observations. Host load sampled
before each process was 20%, 13%, 15%, 19% and 7%. The earlier run at
65 to 100% load showed the same direction for every capacity at least as
large as its block. Use the lower-load repeat for the figures below.

| Capacity | Frames | Sample loop ns/frame | Copies ns/frame | Paired ratio |
| ---: | ---: | ---: | ---: | ---: |
| 64 | 64 | 0.995 | 0.208 | 4.77 |
| 512 | 512 | 0.896 | 0.104 | 8.63 |
| 4096 | 4096 | 0.889 | 0.104 | 8.36 |
| 65537 | 64 | 0.997 | 0.182 | 5.48 |
| 65537 | 512 | 0.897 | 0.152 | 5.92 |
| 65537 | 4096 | 0.886 | 0.154 | 5.75 |

The sample loop was slower in 36 of 42 cases, including all 24 with
capacity at least the block length. The latter finding also held on
Rust 1.90 and 1.101 on this machine. Keep contiguous copies for block
compensation. The experiment does not decide the cost of a modulated tap.
Cross-platform performance qualification remains open.

### Inline revision

Five further processes per compiler, same machine and harness, reproduced
the result after enabling cross-crate inlining. For each of Rust 1.90,
1.99.1 and 1.101 the sample loop was slower in 36 of 42 cases, including
all 24 where capacity was at least one block. For the three equal-size
cases Rust 1.99.1 paired medians were 4.33, 7.70 and 7.70. Load ranged
from 51% to 85% on that compiler. This corroborates the direction.
The different host loads preclude a speedup estimate.

## Moving taps

Run the separate integration timing target with
`cargo test --locked --release -p transit-audio-delay --test moving_benchmark -- --ignored --nocapture --test-threads=1`.
The independent test author generated controls and checked each result
against a chronological history. Timings exclude control generation.
On the Windows x64 Ryzen host above, five release processes per compiler
used logical CPU 16. Sampled load ranged from 12% to 55%. Take the median
of the five process medians at each capacity. Ranges below span capacities
8, 17, 64, 67, 512, 521, 4096 and 4099. Units are ns per frame including
one advance and all requested taps.

| Rust | Frames | One tap | Four taps |
| --- | ---: | ---: | ---: |
| 1.90 | 64 | 2.60–3.02 | 8.38–10.27 |
| 1.90 | 512 | 2.45–2.90 | 8.26–10.22 |
| 1.99.1 | 64 | 2.88–3.68 | 10.07–11.82 |
| 1.99.1 | 512 | 2.74–3.50 | 9.45–12.62 |
| 1.101 | 64 | 2.61–3.01 | 8.70–10.22 |
| 1.101 | 512 | 2.42–2.87 | 8.42–10.08 |

For the inline decision, separate Rust 1.99.1 optimized executables
alternated first position across six pairs. Median paired ratios for
forced versus suggested inlining ranged from 0.60 to 0.82 for one tap
and 0.48 to 0.77 for four. The paired runs did not record host load.
These timings are local observations pending native qualification.

Rust 1.99.1 Cortex-M4 assembly of the external wrappers contained
90 and 126 static instructions plus one shared 87-instruction tap
with the original hint. Forced inlining produced 131 and 292 instructions
with no call to the tap. The interpolation uses two binary32 multiplies,
a subtraction and an addition per tap. Counts include error branches.
They are neither cycle counts nor hardware execution results.
