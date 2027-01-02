# MIDI Clock comparison set S1

These are synthetic inputs for a paired replay. The [manifest](manifest.csv)
pins the trace, optional truth, Gaussian seed and reporting budgets before
comparison. SHA-256 covers literal bytes including LF. The driver also pins
the manifest. Keep private traces, readings and reports outside the checkout.

## Run from the repository root

Use Python 3.10+ and append .exe to source_trace on Windows.
Build and score from the same clean Git checkout. Both revision columns
identify that checkout's HEAD. The executable and driver hashes identify
the actual files used. The driver cannot infer how an executable was built.

```sh
cargo build --locked --release -p transit-midi-clock --example source_trace
python -B tools/clock-comparison/generate.py
python -B tools/clock-comparison/identity.py target/release/examples/source_trace
python -B tools/clock-comparison/check.py target/release/examples/source_trace
```

The generator verifies by default. Its --write mode is for reconstruction.
The check uses the line profile's event replay as a stand-in and exercises
the scorer, both reopening modes, budget boundaries and a digest refusal.
It cannot establish agreement with an independent estimator.

Supply one amended midi-reading 1 file per trace under READINGS, matching
the stem and using the .readings extension. Hash the complete midi-capture
envelope even if an adapter strips the envelope for replay. Include exactly
one row per Clock in order, keyed by generation and serial. A truth line
number counts physical lines from one, including both headers.

For detailed JSON on individual cases use the [scorer](../../crates/midi/clock/examples/capture.py).

```sh
python -B crates/midi/clock/examples/capture.py --exe target/release/examples/source_trace --trace tools/clock-comparison/fixtures/steady-120.trace --external READINGS/steady-120.readings
python -B crates/midi/clock/examples/capture.py --exe target/release/examples/source_trace --trace tools/clock-comparison/fixtures/step-120-144.trace --external READINGS/step-120-144.readings --truth tools/clock-comparison/fixtures/step-120-144.truth
python -B tools/clock-comparison/compare.py --exe target/release/examples/source_trace --readings READINGS --out summary.csv
python -B tools/clock-comparison/compare.py --exe target/release/examples/source_trace --private-traces TRACES --readings PRIVATE_READINGS --out private.csv
```

Private mode reads top-level *.trace files with alphanumeric initial
characters and assumes no planted labels. The output must be a new file.
Missing or malformed input aborts the set before output creation.

## Inputs and interpretation

The 38 traces have 768 nominal slots except the 180 BPM grid, which spans
43 complete 18-interval cycles of 250 ms each. Each cycle has two 12 ms,
fifteen 14 ms and one 16 ms intervals. Changes follow zero-based slot 96.
Independent ideal times round to nearest nanosecond, ties to even. The
Gaussian cases share the same noise sequence on both stamps, clamped
to preserve receipt order. Millisecond truncation affects only event time.
Silent stops omit Clocks without advancing serials. A declared omission
advances the serial. The undeclared case leaves a long interval against
one serial increment. Reference periods follow the reported serial distance.
The 100 ms gap is an unlabeled disturbance. Only the 25-period dropout
plants a stall. The signed two-second ramps report peak error and lag.

The [scoring manifest](reference-manifest.csv) supplements the frozen
input manifest. On the 100 ms gap, dropout and undeclared omission, the
summary uses the planted tempo for Clock 98 on both sides when computing
all reference grades, including no_worse. The raw per-file scorer still
describes the observed reference interval there. Use the summary for the
tempo verdict. Pairwise differences, timestamps and labels are unchanged.

Expect 160 CSV rows, one per generation and profile (line or trigger,
event or receipt). The four availability counts partition observed Clocks.
Strict absolute difference counts use the external period as denominator
and only jointly current pairs. JSON columns retain first readings, recovery
episodes including empty spans, reference scores and label results per side.
Episode settled_ns is the median of the last available four consecutive
periods. The episode's within_one_pct is the first hit against that median.

Step columns instead count from one at the first new-tempo Clock. Half
includes equality at the arithmetic BPM midpoint in the direction of change.
Settled begins the final uninterrupted run within 1% of target BPM inclusive.
Any missing reading breaks that run. An empty index means no hit. The
availability columns distinguish no hit from missing readings at the
budgets and end. Both sides use exact rational comparisons. Half by 3/6/12
and settled by 12/24 are descriptive reporting thresholds only. No adoption
limit is implied. The label carries the 12-Clock halfway budget.

## Check the public Rust consumer

From the root, compare the [consumer](../../crates/midi/clock/examples/consumer.rs)
with the replay used by the scorer. The example takes trusted test rows
from this driver. Use the trace parser for external inputs.

```sh
cargo test --locked -p transit-midi-clock --example consumer
cargo build --release --locked -p transit-midi-clock --example source_trace --example consumer
python -B tools/clock-comparison/consumer.py target/release/examples/source_trace target/release/examples/consumer
```

The driver checks all 19 words, exact period choice and current support
after each input for both profiles and stamp policies. A subscriber
joins at the 48th delivered Clock. The first output field records whether
that subscriber read this observation. Separate controls exercise explicit
loss records, a poll and omitted Clocks before transport watermarks.
Both paths use the same estimator.
Agreement checks application wiring and snapshot interpretation only.

## Native and scorer identity

The [identity gate](identity.py) checks the 38 public inputs in ASCII
trace filename order. Each [row](identity.csv) pins the stem and two
SHA-256 digests from the Windows x64 release replay at `816bf2c3`
(Rust 1.99.1, Python 3.12). The first covers validation followed by the
four native replies in scorer order. Each stream uses LF and an eight-byte
big-endian byte length prefix. The second covers the complete library-only
`capture.score` report as default ASCII JSON in insertion order plus LF.
Each aggregate hashes the concatenated raw digest bytes for its column.
The [paired check](truth_gate.py) then drives the comparison with the
synthetic identity readings from `check.py`. The [paired pins](paired.csv)
cover all 160 rows, including the 52 with truth files. Each row identifies
the case, epoch and profile and hashes the default ASCII JSON encoding of
the ordered CSV field names and literal values. Exclude only the two
revision labels and the executable and driver hashes. This checks scoring
against fixed inputs. The external columns are self-comparisons because
the library generated the identity readings. Only library results against
independent truth or reference periods provide accuracy evidence. The
controls perturb the library halfway crossing, post-deadline availability
count and steady-tempo error count separately. No external adapter is
qualified here.

Native DSP runs the same pins on every scheduled host and compiler.
Full qualification and main pushes with code changes run all eight jobs.
Pull requests defer macOS on Rust 1.90 to qualification. Prose-only
changes can skip the matrix under [0022](../../docs/adr/0022-macos-capacity.md).
Estimator periods use integer arithmetic. Display BPM constructs binary64
bits directly. The Python report also includes floating conversions and
square roots. Check both layers even when all integer replies agree.
On a digest mismatch, compare the first case in `target/s1-difference`
against a replay of the pinned revision. Stop on any difference. Never
relax the comparison or regenerate pins for an individual platform.
