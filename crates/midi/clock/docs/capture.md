# Score captured MIDI Clock timing

The offline scorer accepts an unchanged [v1 trace](trace.md) or the
envelope below. It uses Python 3.10+ and the Rust replay from the same
revision. Build from the workspace root. Use a private location for
input and output. The JSON includes original timestamps. The tool
holds the trace and results in memory. Never run it on an audio thread.

~~~sh
cargo build --release --locked -p transit-midi-clock --example source_trace
python -B crates/midi/clock/examples/capture.py --exe target/release/examples/source_trace --self-test
python -B crates/midi/clock/examples/capture.py --exe target/release/examples/source_trace --trace take.txt
~~~

## Optional capture envelope version 1

~~~text
midi-capture 1 winmm 1000000 1
midi-clock 1 7 12 1250000
1 - - 0 - start 1 0
2 1000000 5000 1010000 1000000 clock 2 1
3 21000000 5000 21015000 21000000 clock 3 2
~~~

The first line adds a backend identifier (1 to 64 ASCII letters,
digits, underscores, periods or hyphens), declared event resolution and
receipt resolution in positive integer ns or dash if unknown. Follow with
the v1 header. Prefix every data row with three fields in this order.

1. Delivery group or dash. Either mark all wire messages in a generation
   or leave all unmarked. Explicit IDs never decrease. Identical IDs
   require identical receipt times. Separate groups can have the same
   receipt. Poll, loss, cut and reopen always use a dash.
2. Independent reference instant in ns on the common timeline, or dash.
3. Symmetric uncertainty in ns, including mapping uncertainty, or dash.
   Provide the last two fields together on Clocks only.

Use v1 lexical rules. Enveloped lines can occupy 320 bytes including
terminator. The underlying v1 record still fits in 256. The producer
must unwrap counters and document its epoch mapping separately. The
scorer cannot recover a device origin or infer physical precision.
Remove the first line and the three prefix fields to recover plain v1.
The original v1 parser remains strict.

## Reading the result without a reference

Each epoch starts at the header or after a reopen. A reopen closes
the preceding epoch, including any stall it reports. Observations
describe input before either profile is applied.

* Stamp intervals use consecutive Clocks within transport and loss
  boundaries, breaking on missing stamps. Observed resolution is the
  smallest nonzero absolute difference. Report the exact histogram of
  signed differences modulo 1,000,000 ns, rollback count, mean,
  population standard deviation, extrema and nearest-rank percentiles.
  Each tie gives one-based Clock index, physical file line and distance
  in Clocks from the preceding tie in that span.
* Median positive spacing implies a tempo at 24 Clocks per quarter.
  An interval within a quarter spacing of two or more median spacings
  suggests a possible omission. Report line and inferred missing count.
  Changes in tempo, pauses and bunching can mimic omissions. The
  replay never inserts events or changes serials based on this hint.
* Messages per group counts wire messages including transport. Without
  IDs infer groups by equal receipt per generation. Transport entries
  give the nearest Clock by receipt and transport minus Clock ns.
* Mapping fits receipt minus event against elapsed event time for all
  paired Clocks in the epoch. Positive ppm indicates increasing delay.
  Offset is fitted at the first event. Residuals round to nearest ns
  with ties to even. Without variation only the mean offset is known.
  Drift here includes delivery and mapping effects.
* Validate the supplied trace before replaying the two
  [study profiles](characterization.md) with event time (receipt
  fallback) and with receipt alone. Expiry always uses receipt. Each
  period table contains all Clock lines. Only current periods enter
  availability. A held period does not count as current. Withdrawals
  include non-Clock observations and give the leading diagnostic from
  the same-version snapshot, not a physical cause. Stalls give line,
  stall instant and identity. Missing observations use JSON null.

## With a reference

Position error is the paired source timestamp minus the reference,
even if cadence is unavailable. Never substitute an unpaired stamp.
Period error is the current estimate minus reference elapsed time per
serial interval ending on this Clock. Pair adjacent referenced Clocks
only, without crossing transport, loss or reopen. An increasing serial
gap preserves the true divisor. Require increasing reference instants
within each such pair. A varying tempo makes this a comparison with
the preceding interval average. The conservative uncertainty is the
sum of the two declared uncertainties divided by the serial distance.
No externally referenced accuracy is reported on unreferenced rows.

## Compare another estimator

Add `--external readings.txt` to the trace command. Supply one record
per Clock, in trace order, including unavailable observations. The first
line and two example rows follow. Replace HEX in both side files with
the 64 lowercase hexadecimal digits of SHA-256 over the exact input trace
bytes, including any final newline. Generate it with the readings.
The report records all input digests. This detects accidental mismatches
between takes. It cannot detect an estimator writing shifted values
under correct keys or an incorrectly assigned digest.

~~~text
midi-reading 1 HEX
7 1 - -
7 2 62500000/3 0
~~~

Each row contains generation, serial, current period in ns and stall
flag. The keys must match the trace exactly. A period is a positive u128
or a positive u128 numerator and positive u64 denominator separated by
`/`. Use `-` when no current reading exists, including a historical hold.
Stall 1 means the estimator reported a stall after the previous Clock
through this Clock, starting at generation open for the first row.
Use 0 for none and `-` for unknown. Both side files use the
[v1 lexical rules](trace.md) and 256-byte line limit. The scorer rejects
the entire comparison on a malformed file or misaligned key.

Each epoch gains an `external` series and a `paired` table per profile
and stamp policy. Columns are named in the output. A row includes the
serial, availability class, signed period difference in ppm relative to
the external period (library minus external), and both stall and
withdrawal observations. The four availability counts cover every Clock.
Percentiles use nearest ranks among paired readings. Strict magnitude
counts over 1,000, 10,000 and 50,000 ppm use exact ratios.

Library events map to the first Clock at or after the event in producer
order. Events after the last Clock remain in the original series.
Outside withdrawals are observed changes from available to unavailable
at Clocks only. The file cannot reveal an intervening withdrawal and
recovery, the exact stall instant, the cause of withdrawal or an outside
phase estimate. A missing stall flag remains unknown.

An episode starts at generation open, each transport, loss or cut, and
each inferred gap on either stamp. The gap Clock belongs to the new
episode. Number Clocks from one. For each estimator report first reading
and first reading within 1% of its own settled period. Scan backward
for the last four consecutive Clocks with available periods and use
their median. Skip incomplete trailing runs. This is a
retrospective proxy. A crossing can precede stable tracking. Empty or
insufficient episodes retain nulls.

### Reference and labeled events

Per epoch, each profile compares against the same external baseline.
Report first admission and equality (b). When adjacent reference pairs
exist, report availability, raw counts and the shares of current tempo
readings outside 1% and 5% (a1, a3). The denominator includes only
eligible reference intervals, with the conditional shares restricted to
current readings. No current readings means no conditional verdict.
The older unconditional comparison also checks for newly severe errors
on matched Clocks. If either side has no eligible readings, `old_no_worse`
is null and `ungraded_reason` names the side or sides without readings.
Tempo error uses reference period divided by measured
period minus one. These comparisons use central instants. Inspect the
per-row reference uncertainty before interpreting a difference.

Optionally add `--truth labels.txt` with `--external` for known events.
Reference instants alone cannot identify the cause of a gap or change.
The sparse file starts with `midi-truth 1 HEX`. Each following row begins
with the physical one-based trace line number of the first affected
Clock, counting all headers. Lines must increase strictly. Each label
ends before the next label, a transport, loss, cut or epoch end.

| Remaining fields | Meaning |
| --- | --- |
| `step OLD NEW DEADLINE` | Distinct positive u64 tempos in micro-BPM |
| `stall DEADLINE` | First Clock revealing a real stall |
| `ramp SLOPE` | Signed micro-BPM per second, positive u64 magnitude, minus only for falling |
| `end` | Stop the previous label before this Clock |

DEADLINE is a positive u64 Clock index within the labeled span, starting
at one. A step deadline beyond the labeled span invalidates the input.
Supply it independently of both columns. For the admission study
use the frozen control crossing plus two Clocks at exactly 1%, one for
steps of at least 5% including doubling, or the control stall detection
plus one. Record the control and any alternative budget with the fixture.

Each side crosses halfway at the first current tempo reaching or passing
the midpoint in the change direction (c). For both the whole step and
the part strictly after the deadline, report available readings alongside
exact old tempo readings (a2) and all readings on the old side of halfway.
This includes returns after a timely crossing. Missing a deadline and
reporting a stale value are different observations. Stalls use the first
positive flag (d). An unknown flag before that hit makes the first index
uncertain. A hit by the deadline still establishes timely detection.
An incomplete horizon without a hit or missing stall evidence through
the deadline leaves lateness unknown.

For ramps (e), report maximum absolute relative tempo error in ppm and
maximum absolute tempo error divided by the absolute slope in ms, plus
library minus external for each peak. Differences use only reference
intervals with both readings (`paired`). The `own` figures include
all eligible intervals for each side separately. No common readings
means null differences.
No ramp threshold or overall adoption decision is implicit.
