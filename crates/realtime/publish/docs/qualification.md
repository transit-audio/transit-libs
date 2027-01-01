# Publication qualification

Candidate evidence only. No application adoption claim.

## Observation and collision checks

Run `cargo test --locked -p transit-realtime-publish --all-features`
in a dedicated test invocation. The named callbacks force odd entry,
odd validation and completed replacement across both presence transitions.
The waiting tests use timeouts only for deadlock detection. The archive
consumer runs the same tests with the feature forwarded.

The plain observer tests arm each point separately on a dedicated
reader thread. A second thread completes sixteen real publications.
Test both fixture isolation and recovery after a reader hook unwinds.
The schedule test checks both offsets for empty and populated slots.
Two independently configured slots also check the point names in order
and removing one callback while the other remains armed.
Consumer pause counts and mutation of the actual adapter call remain
separate downstream checks.

Run `cargo run --locked --release -p transit-realtime-publish --features test-hooks --example collisions`.
Each result is a batch average per sixteen failed attempts. Busy holds a
writer at odd. Changed includes a full same-thread twelve-word publication
per attempt before validation. Compare pause versus no pause within a
case. Do not treat the difference between cases as reader cost. Both
include assertions and black boxes. Neither models scheduling or workload
frequency. Inspect the separate uninstrumented tail measurements too.

Install `rustup component add llvm-tools-preview` and run
`python tools/verification/publication_compare.py` at the repository
root with full Git history. The script compares optimized native code
to 2063838e with the same compiler, for default and arc builds. Both
revisions must meet identical size and alignment assertions for widths
1 through 19. On native targets also execute the layout probe and check
every reported width. Compare two- and twelve-word plain observations,
twelve-word reads with one and runtime attempt counts, and a two-word
writer. Reject instruction differences including branch
targets. Inspect the dumps under target/publication-lowering. A target argument
is for cross-inspection only and cannot qualify native execution.

## Schedules

Run `cargo test -p transit-realtime-publish --all-features --test schedules -- --nocapture`.
The test includes the production protocol with a substitute for its atomic
word. Replay prior results, schedule one new operation, discard speculative
work beyond it and merge identical memory and actor observation histories.
Readers are read-only. Every two-reader schedule projects onto two of
the explored one-reader schedules with the same writer. This reduction
checks per-reader safety, with no assumption of simultaneous freshness.

For two-word payloads the snapshot case visits 5,758 prefixes over
publish, clear, publish and two attempts. Two successive single-attempt
reads visit 6,859 prefixes and require nondecreasing successful versions.
Two consecutive values without an intervening clear visit 406. The
terminal case visits 2,139 and 1,922 prefixes for independent observations
of generations one and two across opening, close, competing claims and
reopen. A repeat after success uses a different payload. There are
49 writer claim prefixes and 12 per terminal role. The counter test
translates a three-bit window to the end of the real counter.
This is a bounded exploration of sequential consistency. It does not
establish weak-memory behavior for any weaker ordering.

Run `python tools/verification/publication_mutants.py` at workspace root.
Run the original and eight protocol faults, then a fixture control
and four faults covering omitted, conditional and displaced stops.
Each fault must fail its named test. Both
sequence operations wrap in the exhaustion control so the assertion
detects reuse. Moving a payload store before the odd marker initially
escaped because both writes followed an empty slot. Keep the adjacent
values test. A missing
producer claim originally escaped the test before both the claim and
release flag values were checked. Keep this mutant.

## Generated code

Run `python tools/verification/publication_lowering.py` with target triples
and inspect the dumps in target/publication-lowering. Rust 1.99.1 on
Windows x64 built both profiles for x86_64-pc-windows-msvc,
x86_64-unknown-linux-gnu, aarch64-apple-darwin and
aarch64-unknown-linux-gnu. No generic atomic or sync helper references
were found. Release claim and close use locked compare-exchange on
both x64 targets and CASAL on Apple. Linux ARM64 references
__aarch64_cas8_acq_rel. The compiler-builtins object for that target
selects CASAL or an LDAXR/STLXR retry loop. Do not infer wait freedom
for this exchange. Cross-compilation does not establish native execution.
**Linux ARM64 baseline is unqualified for callback adoption.** The script
flags outlined calls and lists backward branches for control flow review.
The separate Linux ARM64 release probe compiled with +lse emits CASAL in
both terminal paths. Its one backward branch at 0xb8 targets the common
return block at 0x88 in snapshot_read. This is not a retry. It requires
an LSE-capable CPU and does not change the workspace target baseline.
Check final linked lowering and actual deployment CPUs before adoption.

## Preliminary cost

Run `cargo run --release --locked -p transit-realtime-publish --example cost`.
Windows x64 MSVC, Ryzen 9 5900X, Rust 1.99.1, defaults. Host CPU load
23% before, 12% after. Median of five runs of 1,025 batches of 512.
Each cell is minimum / median / p99 of batch averages in ns per operation.
Concurrent reads include contended outcomes with one attempt.

| Words | Publish | Idle read | Concurrent read |
| ---: | ---: | ---: | ---: |
| 2 | 8.79 / 9.57 / 10.74 | 2.54 / 3.12 / 3.32 | 2.34 / 4.69 / 5.27 |
| 12 | 26.37 / 26.95 / 32.23 | 2.93 / 3.12 / 4.88 | 3.91 / 11.72 / 13.87 |
| 19 | 38.87 / 40.82 / 53.52 | 5.27 / 5.66 / 9.96 | 5.47 / 15.04 / 19.92 |

These are throughput observations. Individual callback tails, comparison
with the prior application paths, suspended writer timing and native
cross-target measurements remain adoption gates.
