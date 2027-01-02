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
