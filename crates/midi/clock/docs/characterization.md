# Following a MIDI Clock master

[Full results for 380 synthetic cases](../examples/clock-results.csv)
cover 291,670 delivered Clocks. They describe two example settings.
They do not establish hardware performance, an audible limit, or a
recommended tempo policy. No estimator settings changed.

## What a player could notice

**Keep the pulse timestamp when batching messages.** At 300 BPM, a
Clock arrives every 8.33 ms. With 10 ms delivery batches, assigning
the callback time to each pulse produced 127 ties. Only five of 768
Clocks had a current estimate, all at 250 BPM. Both profiles lost
validity at 50 ms and stayed unavailable for the remaining 6.35 s.
Keeping the individual pulse timestamps gave 767 current readings at
300 BPM to three decimal places. Delivery was still up to 8.33 ms late.
A correct tempo estimate cannot recover the time already lost to delivery.

**The serial count matters as much as the timestamp.** At 100 BPM,
24 periods span 600 ms. With consecutive serials, one long interval can
sound like a slowdown. These are the measured minima for the same
delivery schedule. The known-gap control advances the serial by 24.

| Interval | Consecutive, line | Consecutive, trigger | 23 known omissions, both | Stall facts |
| --- | ---: | ---: | ---: | ---: |
| 599,999,999 ns | 27.368 BPM | 28.349 BPM | 100.000 BPM | 0 |
| 600,000,000 ns | 27.368 BPM | 28.349 BPM | 100.000 BPM | 0 |
| 600,000,001 ns | 100.000 BPM | 100.000 BPM | 100.000 BPM | 1 |

At equality the line's next-pulse prediction missed by up to 66.35 ms.
One nanosecond later the count suspended and resumed once. The returning
Clock had no current period. The next one restored it 25 ms later.
Without evidence of omissions, a pause and missing messages can look
the same. Do not infer a missing count from elapsed time alone.

**Availability depends on the seed.** At 120 BPM with 5 ms Gaussian
jitter, the original line run lost just the startup Clock. Only 65 of
500 more runs did that well. Unavailable Clocks out of 768 were:

| Profile | Mean | Median | 95th percentile | Worst total | Longest gap in Clocks |
| --- | ---: | ---: | ---: | ---: | ---: |
| Line | 48.038 | 49 | 108 | 169 | 48 |
| Trigger | 369.498 | 370 | 439 | 501 | 65 |

In the reserved 120 BPM, 5 ms Gaussian runs, the line was current on
359,078 of 384,000 Clocks. Of those readings, 207,713 (57.85%) were
over 1% wrong in tempo. The trigger had 198,445 current and 120,094
(60.52%) over 1% wrong. Availability alone overstates tracking quality.

## Which stamp to use

With one message per callback and an independently verified exact
delivery time on the event timeline, use that time directly. At 60,
120, 174 and 300 BPM this control had less than 0.5 ns of position
error and no more than 0.002 ppm settled period error as displayed.
That premise fails when several events share one delivery time.

Millisecond event stamps alone kept a current fit from Clock two
onward on all four clean grids, even with 10 ms callback batching.
The table gives worst absolute position error in microseconds and
settled RMS period error in ppm. Both profiles gave the same results.

| BPM | Truncated µs | Rounded µs | Truncated ppm | Rounded ppm |
| ---: | ---: | ---: | ---: | ---: |
| 60 | 666.67 | 333.33 | 124.57 | 123.84 |
| 120 | 833.33 | 500.00 | 655.85 | 920.59 |
| 174 | 988.51 | 494.25 | 820.09 | 808.55 |
| 300 | 666.67 | 333.33 | 622.85 | 619.20 |

These stamps suffice for continuous acquisition on these traces. A
tighter position requirement than half a millisecond for rounding or
one millisecond for truncation needs better evidence. The RMS ordering depends
on alignment, including whether nearest-even ties occur. With delivery
alone at that tempo, 0.1 ms Gaussian noise gave 369 ppm RMS and 1 ms
gave 3,690 ppm on the line profile. The better source depends on the
path. Do not average the stamps blindly. For batched or variably delayed
delivery, keep event time for cadence and receipt time for expiry.
An exact read of a late callback is still late.

Fixed batches of 2, 4 and 8 messages sharing one stamp never acquired
a current period at any tested rate. Repeated ties interrupt recovery.
A missing error statistic in these rows means there was no estimate.
The delivery displacement remains measurable.

## Clean controls and transitions

Both profiles admitted the second Clock on every steady run. The final
column is the worst absolute period error in the last 128 pulses,
rounded to 0.001 ppm. A displayed zero can include rounding error.

| BPM | First valid after first receipt (ns) | Max ppm |
| ---: | ---: | ---: |
| 30 | 83,333,333 | 0.000 |
| 60 | 41,666,667 | 0.000 |
| 120 | 20,833,333 | 0.000 |
| 174 | 14,367,816 | 0.002 |
| 300 | 8,333,333 | 0.001 |

For a step from 120 BPM, the first time within 1% for four consecutive
pulses is measured from the change. A 1% step can satisfy that criterion
before reaching halfway. The halfway measure makes that lag visible.

| Step | Line halfway (ms) | Line within 1% (ms) | Trigger within 1% (ms) |
| ---: | ---: | ---: | ---: |
| −20% | 156.250 | 286.458 | 52.083 |
| −5% | 131.579 | 197.368 | 197.368 |
| −1% | 126.263 | 21.044 | 21.044 |
| +1% | 144.389 | 20.627 | 20.627 |
| +5% | 138.889 | 178.571 | 178.571 |
| +20% | 121.528 | 190.972 | 52.083 |

For +20% the trigger withheld the period from 34.722 to 52.083 ms after
the change. For −20% the line accumulated 33.85 ms of period error over
one beat. On the ±10 BPM/s ramps both profiles lagged by up to 123.53 ms
rising and 147.78 ms falling. No overshoot reached 0.001 BPM on the
clean transitions.

One and 84 known omissions at 120 BPM preserved the count and rate.
Stop with continuing Clocks yielded 48 idle pulses and no withdrawal.
A silent Stop followed by Continue withheld the period for 41.67 ms,
until two fresh Clocks had arrived.

## Reproduce

From the workspace root with Python 3.10 or later and the locked toolchain
dependencies, run the following. Add `.exe` on Windows. Use the path under
your Cargo target directory if customized.

~~~sh
cargo test --locked -p transit-midi-clock --example source_trace
cargo build --locked --release -p transit-midi-clock --example source_trace
python crates/midi/clock/examples/characterize.py --exe target/release/examples/source_trace
python crates/midi/clock/examples/characterize.py --trace line:100:stall:0 > take.txt
target/release/examples/source_trace < take.txt
~~~

The [generator](../examples/characterize.py) compares the entire CSV by
default. Use `--write` only to replace the evidence after review. Any
row's first four fields joined by colons select its [trace](trace.md).
The generator drives the example as a subprocess. It never estimates
the reported tempo in place of the crate. For steady, stamped, millisecond, step,
ramp and missing-pulse line runs it checks every admitted fraction by
cross multiplication against a separate all-pairs slope over the last
13 observations, and checks availability.

## Inputs and measures

* Each case starts with Start and 768 nominal slots, indexed 0 through
  767. The master starts at 1 s. The line uses 12 intervals and a
  1.25 ms floor. The trigger adds a 3 ms residual setting and fraction,
  growth and consistency values of 16,384 each. The two runs share input.
* Master times use 48-digit decimal arithmetic and nearest-even rounding
  to integer ns only for input. Jitter uses Python Random seed 20270102
  reset per case, 53-bit midpoint draws and the polar method for Gaussian
  pairs. Amount is uniform half-width or Gaussian standard deviation in
  microseconds. Apply a running maximum for ordered receipts and stamps.
  The result can contain ties. Each row represents one seeded realization.
* Burst and stamped amounts are callback spacing in ms. Round delivery
  up to the callback grid. Burst uses that time as the stamp. Stamped
  retains the rounded master time.
* Floor-ms and round-ms quantize exact rational event times to whole
  milliseconds by truncation or nearest-even rounding. Amount zero
  delivers at the original instant rounded to ns, 10 on the next 10 ms
  boundary including equality. Batch amount is the number of consecutive
  messages sharing the last pulse's stamp and delivery. Delivery-uniform
  and delivery-gaussian omit the event stamp. They use the same jitter
  draws as above with at least 1 ns between successive receipts. Noise
  is displacement about the master grid, not measured driver latency.
* Change the tempo immediately after slot 96. Steps use signed percent.
  Ramps use signed BPM/s for 10 s at magnitude 1 or 2 s at magnitude 10.
  At elapsed seconds t, pulse count is 0.4 times the integral of BPM.
  Invert this quadratic for each pulse and hold the endpoint thereafter.
* Missing skips slot 97. Repeated skips every eighth starting there.
  Stop pauses the pulse train for an extra second. Stopped-clocks sends
  Continue after 48 more Clocks. Stall and known-gap add the signed ns
  amount to 600 ms and poll immediately before the returning Clock at
  its receipt.
* First Clock is one-based among deliveries. Elapsed ns start at the
  first Clock receipt. Unavailable and longest invalid count Clock rows
  including startup. Withdrawals, restorations and first out/back times
  use all input rows after first admission. Worst hold is the longest
  observed withdrawal until restoration or the last receipt. These
  measures do not interpolate between events.
* Settled statistics use only current readings in slots 640–767.
  Signed period error is one million times (estimated period divided by
  instantaneous ideal period minus one). Report absolute maximum, RMS
  and sample count. Min and max BPM span all current readings.
* Delivery is worst absolute receipt error. Position is the worst
  absolute difference between the source phase stamp and the ideal
  master instant at that serial when current. Next uses the stamp plus
  one current period against the next ideal pulse. Beat sums 24 current
  periods and compares with ideal elapsed time over consecutive valid
  slots. Skip predictions and beat windows crossing a deliberate pause
  or long gap. These diagnostics do not model audio rendering. A missing
  beat result can mean no complete valid window survived.
* Half measures elapsed ms from change to the first valid halfway crossing.
  Settle uses the first of four valid readings within 1% of final BPM
  after the step or ramp end. Ramp lag is the largest absolute BPM
  difference divided by the slope magnitude during the ramp. Overshoot
  measures excursion beyond the instantaneous master in the direction
  of the change. Facts aggregate actions, stalls, retirements, resumes,
  omitted serials and pulse diagnostics. A dash means no observation.

The [cadence contract](../../../../docs/adr/0027-clock-cadence.md)
defines exact comparisons, admission and recovery. The
[message contract](../../../../docs/adr/0029-clock-messages.md) defines
counts and stall ordering. Observed errors and delays above are specific
to these traces. Run the broader qualification in the cadence contract
before choosing settings for hardware.

## Admission, accuracy and missing messages

Run from the workspace root with Python 3.10 or later. Add `--write` to
replace tables instead of checking them.

```sh
cargo build --release --locked -p transit-midi-clock --examples
python -B crates/midi/clock/examples/followup.py target/release/examples
```

* [Jitter](../examples/jitter-results.csv) repeats all 200 profile and
  jitter combinations with seeds 0 through 499. Both examples use the
  public source. For bulk replay round normalized draws to billionths
  before scaling to ns. Quantiles use nearest rank. Worst is the largest
  unavailable total, worst run is consecutive, never counts seeds without
  admission, startup only means one missing Clock. Bad period counts
  readings over 1% absolute period error across all 384,000 pulses per
  cell. Indexed columns count current readings and give their absolute
  period errors in parts per billion, rounded half up.
* [Stamp comparisons](../examples/stamp-results.csv) use 192 deliveries.
  Clock 49 introduces the disturbance. First is the first current Clock,
  missing includes startup. Bad counts current readings over 1% **tempo**
  error from Clock 49 onward. Bad ms is their total in ideal periods,
  excluding withdrawals. Recovery counts pulses before four consecutive
  accurate readings. Behind is the final count deficit in Clocks, also
  converted to ideal ns. Minimum BPM and maximum absolute phase stamp
  error span the run. RMS uses current readings in the last 64. Indexed
  ppm columns give absolute period error at the named Clock.
* [Alignment](../examples/alignment-results.csv) shifts the master by
  0 through 96 multiples of 1/97 ms rounded to ns, over 96 deliveries
  each. The line could be current at Clock two with 40,000 ppm period
  error at 120 BPM or 80,000 ppm at 300. At Clock 48 these maxima were
  879.121 ppm. Neither constitutes a convergence guarantee.

At 120 BPM unreported omissions of one, two and three messages drove
the line down to 107.59, 97.50 and 89.14 BPM. Each spent 250 ms outside
1%. The count stayed behind by 20.83, 41.67 and 62.50 ms respectively.
With 23 hidden omissions the count stayed 479.17 ms behind even after
stall and resumption. Advancing the serial across the same gaps kept
all current readings within 1% and the final count exact. The original
missing and repeated cases both use known omissions.

One pair sharing the second stamp cost the line 24 additional missing
readings at 120 BPM. Pairs every 6 or 24 prevented recovery. Tie amount
zero means one pair, otherwise it is the recurrence in Clocks. Batch
amount is group size. Callback uses the receipt grid as the event time,
accurate preserves individual stamps.

### Time domains and limits

Guaranteed by construction for an ideal ms quantizer at **any**
alignment, truncation loses less than 1 ms and nearest rounding differs
by at most 0.5 ms. These bounds apply to the stamp alone. For floor
and nearest, amount is callback spacing in ms, zero means exact delivery
rounded to ns. Event uses event time for both inputs, delivery uses
receipt for both, split preserves each. Midpoint averages the two
times rounding down for cadence. Project clips delivery to the event
cell (closed half-ms limits for nearest, through 999,999 ns after a
truncated stamp). Projection preserves the cell and recovers exact
deliveries within it. With 10 ms batches and rounded stamps at 120 BPM,
line RMS was 908 ppm split, 1,010 projected, 6,588 midpoint and 13,661
delivery. Projection, midpoint and delivery all lost the half-ms position bound.
Projection reached 1.0 ms versus 0.5 ms split. The original instant and
the projected time can lie at opposite ends of the same cell.

Late delays one receipt by the stated ms and queues following events
behind it. The reducer expires strictly after 24 admitted periods from
the previous receipt (12 s before admission). The period query separately
ages the latest cadence stamp. At 120 BPM the split replay saw no stall
at 100 or 300 ms and one stall and resume each at 510 and 1,000 ms
despite perfect stamps. Event-only replay avoided both by advancing
on event time. That requires a complete ordered timeline including
polls. A live caller that has already polled past expiry cannot undo
it with a late stamp. Use original ordered receipt times when replaying
a downstream backlog. A genuine delivery gap cannot establish whether
the master stopped. All counts and errors here are measurements.

See the [admission experiments](admission.md) for paired comparisons
of three alternatives on development and reserved seeds.

### One delayed Clock

After steady arrivals exactly one period P apart, with admitted period
P, a pulse delivered D late leaves P + D since the prior receipt.
A stall occurs for D **greater than** 23P. Equality is still timely.
These are ideal bounds. On integer traces compare actual elapsed ns
against the floor of 24 times the admitted rational period. Even ns
rounding can matter at equality.

| BPM | 23P in ms (approximate) |
| ---: | ---: |
| 30 | 1916.667 |
| 60 | 958.333 |
| 100 | 575.000 |
| 120 | 479.167 |
| 174 | 330.460 |
| 300 | 191.667 |

### Tempo changes under jitter

[Step results](../examples/step-results.csv) use the jitter study draws
with a 120 BPM start and a change just after slot 96. Both stamp and
receipt move together. Each row covers 500 runs of 768 Clocks.
First seed identifies development (0) or reserved (10000). See
[admission scoring](admission.md) for reproduction. The first 24 and
all 671 post-change Clocks have separate current counts, availability,
unconditional error counts and shares among current readings. Half
is the first current halfway crossing, settle the first of four
consecutive current readings within 1% of target. Report missed runs
separately and nearest-rank percentiles of hits. Recross counts runs
that return to the old side before the end of the first 24. An early
crossing can be noise.

For a +20% change with Gaussian jitter on reserved seeds, the trigger
crossed halfway earlier at the median for all three jitter levels.
At p95 it crossed earlier at 0.5 ms and later at 1 and 2 ms. The last
two columns cover the first 12,000 post-change observations per row.

| Jitter ms | Profile | Half p50 / p95 in Clocks | Current | Over 1% wrong among current |
| ---: | --- | ---: | ---: | ---: |
| 0.5 | Line | 7 / 7 | 12,000 | 5,028 (41.90%) |
| 0.5 | Trigger | 3 / 4 | 11,500 | 1,417 (12.32%) |
| 1 | Line | 7 / 7 | 12,000 | 5,208 (43.40%) |
| 1 | Trigger | 3 / 26 | 10,845 | 2,528 (23.31%) |
| 2 | Line | 7 / 7 | 12,000 | 6,649 (55.41%) |
| 2 | Trigger | 4 / 29 | 8,040 | 3,798 (47.24%) |
