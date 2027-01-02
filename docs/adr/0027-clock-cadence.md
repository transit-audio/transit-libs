# 0027 · Estimating MIDI Clock cadence from arrival times

Status: Accepted for implementation. No production
window or admission tuning selected.

The [causal timing amendment](../../crates/midi/clock/docs/adr/0003-causal.md)
reserves status bit 49 and changes early period queries.

## Amendment · Silent stopped intervals

For the ordered [message source](0029-clock-messages.md), remember a
Stop even if already stopped. At Start or an effective Continue after that Stop,
with no intervening Clock, clear the line, raw fit and pending step
immediately. Withdraw the current reading. The first eligible returning
Clock seeds a fresh line. Require a new admissible interval before
reporting a rate. Keep the last admission and its time available through
`last_admission()` for caller hold and expiry. A held rate is never a
current reading. Preserve the arrival and serial watermarks, expiry latch,
recovery state, phase pair and any quarantine. Restart the quarantine
interval count at zero as for other breaks. Do not report loss.

Consume the remembered Stop on that Start or Continue, any accepted Clock
(including rollback), unknown loss or reopen. For each source, supply
the cumulative Clock count on every control or on none. With a known
Stop watermark, a later increase proves intervening Clock activity,
including at Start or Continue. Without watermarks only delivered
Clocks establish activity. If callers mix modes, a count supplied
after an unmarked Stop can include earlier omissions. An increase
over the last known count cancels the match even in that case.
An unknown watermark alone supplies no evidence of activity. Position
alone, polling and rejected inputs do not cancel the match. Repeated Stop
starts a new observation span.

At 20 ms spacing after four pulses, a 200 ms silent interval and one
normal interval previously admitted 40.888 BPM instead of 125 even with
step detection. Do not rely on the trigger to remove pauses. Clearing
on every control would discard valid continuous timing. This rule costs
one interval when both controls fit between ordinary pulses. It retains
the fit if even one stopped Clock precedes silence. Revisit if device
traces establish that mixed behavior. Replay these cases before changing
consumer pins. No new tuning, allocation or snapshot fields.

This extends the former Continue-only rule. At 125 BPM, a 375 ms
gap between consecutive Clocks across Stop and Start drove the
12-interval line to about 41 BPM on returning Clocks six and seven,
with full support. Expiry alone cannot protect intervals up to and
including 480 ms. Match at the control so the consumer needs no
second transport tracker. Preserve the fit on an unpaired Start.
Replay both boundaries and continuously clocked controls before
adoption. The remembered Stop remains private to the ordered source.

## Decision

Use one estimate for a source. Give control and monitoring the same
measurement, confidence facts and expiry predicate. A displayed number
may smooth that result in the application. It cannot feed the measurement
back. A device-frame fit with nominal-rate drift gates and a fixed
freshness horizon cannot follow arbitrary musical tempo steps.

Compare fits with a free intercept over 12 and 24 retained intervals
first. The four-interval endpoint estimate stays a control. Configure
2–24 intervals at construction. The same estimator supports a fixed
window for comparison and a two-pulse step trigger. Choose settings
on recorded evidence and consumer budgets. Fixed windows alone have
unacceptable large-step lag. No second fit for the callback or display.

## Inputs and ownership

- One generation per source, opaque u64. Each pulse supplies a strictly
  increasing u64 pulse serial and a u64 monotonic host arrival stamp
  in ns. Known missing pulses consume serials. Other messages do not.
  Mark unknown-size loss separately. Never invent omitted timestamps.
  Deliver true per-pulse stamps when available. Retain original ordering,
  backend, resolution, quality and provenance at the caller.
- 24 pulses per quarter. Admit only periods in [2,500,000, 500,000,000]
  ns inclusive (1,000 to 5 BPM). No guard band. This tests the fitted
  period, not each interval. Validate construction before mutation.
- The caller owns raw counts and transport, drains the ingress queue
  through receipt time before acting on silence, polls without incoming
  bytes and acts once per edge. Predictive lookups cannot mutate history.
  Validate source and age. Choose and document one minimum retained count
  for rendering, including after truncation. Admission alone does not
  guarantee lock. Never feed a display smoother back into control.

## Update order and refusal

1. Reset to a fresh generation clears everything. Foreign identity and
   duplicate or decreasing serial refuse unchanged. Consuming u64 maximum
   sets exhausted after processing that pulse. Allow reads and breaks
   but require a fresh generation for more pulses. Never wrap.
2. For a newer serial, record the serial even if its timestamp regresses.
   Compare against the latest accepted stamp. If earlier, reject the
   timestamp, flag the hole, saturating-increment the u64 rollback count,
   cancel pending step evidence and leave the fit and age origin intact.
   The next good pulse spans the hole by serial difference. Persistent
   backend faults are a caller decision. Equal stamps count as pulses but fail the short-interval guard.
3. A break of unknown size clears points and detector evidence. Preserve
   serial, last accepted arrival, last admitted period and its stamp.
   Withdraw the current rate. Enter recovery. Expiry still ages from
   that arrival even if the cable is now disconnected.
4. Before ingesting a valid stamp, evaluate silence against the previous
   snapshot. Report prior expiry even on recovery. Latch detected silence until admission.
   In either recovery state, test the newest eligible pair
   alone on each arrival. If inadmissible, discard the older point
   before the following attempt. Clear the latch on admission. On first expiry
   outside recovery, perform the same break before appending. While in
   recovery, keep indicating latched silence but do not repeatedly
   clear solely on the old deadline. If more than 24 maximum periods
   separate recovery pulses, start a fresh window. A new explicit break
   always clears points. Polls never clear state. The first subsequently
   admitted fit ends recovery. This allows a slow master to re-establish
   timing even if every new interval exceeds the old deadline.
5. Report a known serial jump separately. Keep its true spacing unless
   the silence or capacity rule cuts history. Apply the short-interval guard
   before step detection, then append unless pending and evict oldest points until count ≤ configured intervals
   plus one and newest minus oldest serial ≤ 255. Flag span eviction.
   At full width this allows 231 omitted pulses across 24 retained
   intervals. It is a resource limit. Never compress ordinals to hide holes.
6. Fit only the remaining eligible points. Zero or one point
   gives no estimate. A slope outside the physical range is diagnostic
   only. Only an admitted fit updates the expiry period and admission
   stamp. Every nondecreasing arrival, even a refused interval,
   refreshes the arrival origin. Present traffic can be unfit to render.

### Transition table

Retained intervals = max(point count − 1, 0), independent of the
newest minus oldest serial. E means preserve expiry basis (the maximum
period before first admission). Entries give actions defined below.
Flags compose. Expiry is processed before the guard. The expired
column assumes a valid non-short arrival. For a simultaneous known
gap also report the gap and use actual serial spacing. A fresh reset
from any row clears all data and flags, restoring startup and no origin.

| Before | Good pulse | Tie or too short | Rollback | Known gap | Unknown break | Expired on ingest |
| --- | --- | --- | --- | --- | --- | --- |
| No origin | P | impossible | impossible | P+gap | B | impossible |
| Primed | A | Q | H | A+gap | B | L |
| Fitting | A | Q | H | A+gap | B | L |
| Recovering | R | Q | H | R+gap | B | R+loss |
| Recovering latched | R+loss | Q+loss | H | R+gap+loss | B+loss | R+loss |
| Exhausted | X | X | X | X | B+X | X |

- P primes one point, E. A appends and fits subject to the detector
  and count/span evictions. Positive in-range, unguarded fits replace
  E and clear recovery. Otherwise E, report the reason and withdraw.
  A gap disarms the detector. If span eviction leaves one point, prime.
- H skips a stamp, records its serial, sets rollback and increments
  the counter, E. A forward jump can make every later correct stamp a
  rollback. Recover when stamps catch up or explicitly change generation
  when the backend origin is known bad. Do not silently lower the watermark.
- B clears points, E, marks unknown loss and recovery, retaining any
  silence latch. L primes one point, E, enters latched recovery.
  R primes if empty, otherwise tests only the latest pair and retains
  just the newest point on refusal. An admissible pair replaces E and
  clears recovery and loss. X refuses new pulses, E. Exhaustion is
  orthogonal to final data and does not suppress aging.
- Q flags short interval and any tie, withdraws, keeps E and starts
  quarantine. For consecutive observations separated by h serials
  require elapsed ns ≥ F h in u128. F is the independent interval
  floor in 1..2,500,000 integer ns inclusive, configured at setup.
  A 1,250,000 ns comparison point is provisional. An interval between
  F and 2.5 ms enters the window. The slope still has the hard
  2.5 ms minimum. For h ≤ 255 compare against the last accepted
  arrival even with an empty fit after a silent pause, unknown loss
  or expiry. Delivery can bunch across a cut even though no interval
  across it enters the fit. Above 255 the existing span limit applies.
  Never fit across a failed interval. Use the newer point only as
  a new seed. A subsequent hole or short interval restarts quarantine.
  A timer expiry or unknown break during quarantine retains the guard.
- Quarantine overrides P/A/R/L admission until **24 consecutive**
  consecutive-serial intervals without refusal. Report historical
  expiry basis, implausible interval reason and count 0–23 meanwhile.
  Withholding itself is not another refusal. Restart on any hole,
  break, raw timeout, rollback or interval below F. During quarantine
  collect at most the configured window, detector disabled. At 24,
  test the window. Admit only an in-range slope. Otherwise report
  refusal and restart the count and window at that point. This
  prevents a stream repeatedly below F from restoring a rate until
  it delivers a clean beat. Such a stream can be withheld indefinitely.
  At F = 1.25 ms, alternating 2 and 3 ms durations remain eligible
  for fitting. A 2 ms slope itself remains inadmissible.

## Ordinal fit and step evidence

For n = 2 through 25 stamps, subtract the oldest serial and time in
integer arithmetic to obtain x and y. Let X and Y be their sums.
Use the **unreduced** period p/q ns per pulse where

- p = n sum(xy) − X Y
- q = n sum(x²) − X².

Both are nonnegative by ordering, q strictly positive. Keep p as u128
and q as u64. For x ≤ 255, each term of the numerator subtraction is
below 2^82 and each denominator term below 2^26. No time-origin cast.
At the next eligible consecutive pulse x ≤ 255, the signed residual in ns is

    [q(n y − Y) − p(n x − X)] / (n q).

Use the same origin even for a confirming pulse (x ≤ 255). Each
product is below 2^96. The signed difference and comparisons below
fit i128 including scaling by 65,536. The predicted timestamp need
never be stored as an absolute floating value.

Choose disabled or enabled at construction. Enabled requires a window
of at least three intervals, a residual floor R in 0..500,000,000 integer ns
and fraction K in 0..65,536 integer units of 1/65,536 period, with
at least one nonzero. A hit requires absolute residual **strictly**
above max(R, K p/(65,536 q)). Cross multiply by n q and 65,536.
No rounding. Do not test a hole, nonconsecutive serial, tied arrival,
recovery or span eviction. Cancel pending evidence on those transitions.
For both hit and confirmation, subtract the oldest retained serial from
the incoming one **before** count eviction. Above 255 skip the test.
If a candidate remains armed at this check, discard it, report
`span_cancelled` and append only the incoming point. This is distinct
from span eviction, which is evaluated after count eviction. Retaining
one origin avoids predicting a different fit at confirmation. The cost
can be one extra pulse before recognizing a step after a large hole.

Also configure growth margin G and consistency tolerance C, each
an integer in 0..65,536 inclusive. They have no defaults.

- With four or more points and an admitted line, a hit freezes its
  sums, origin, residual and newest point for one pulse. Keep the new
  observation as a candidate. Report pending step, withdraw the render
  rate and keep the prior period only for expiry. The next eligible
  pulse tests against the frozen line. A hole cancels the candidate
  and discards its timing evidence. No second estimated rate.
- Confirm only two same-sign hits with |r2|−|r1| **strictly greater**
  than G/65,536 times the frozen threshold. Compare integer residual
  numerators scaled by 2^32 against G n max(65,536 q R, K p).
  For consecutive step candidates x ≤ 255 the loose bounds above
  can be tightened using n ≤ 25, X ≤ 6,375, q ≤ 25² × 255²,
  p ≤ 25² × 255 × (2^64−1). To avoid a wide left shift compare the
  positive numerator difference to the integer floor of the right
  side divided by 2^32. The right side fits u128.
- Require both new intervals a,b at least F and
  65,536 |a−b| ≤ C min(a,b), in u128. A growing pair failing
  consistency reports inconsistent step and starts Q at the newest
  point. A short interval always takes Q first. A confirmed pair
  retains only the pre-hit point and two arrivals, refits, reports
  truncation and two intervals. Otherwise append both normally with
  evictions and no second trigger in that update. A single outlier
  returning to the old line therefore has a one-arrival withdrawal
  followed by ordinary fitting. Disabled bypasses hits only.
- An ideal hidden omission can give equal residuals. Even ns rounding
  can break equality. At 120 BPM with ±1 ms jitter the earlier G=0
  growth-only simulation truncated on 99.9–100% of trials through
  repeated arming, sometimes returning about 80 BPM. This is a
  counterexample to treating the old trigger as a continuity test.
- Example residual floor 3 ms, K=16,384. A clean 120→180 step gives residuals
  −6.944… and −13.888… ms against 5.208… ms. Withdraw at pulse one,
  confirm 180 at pulse two. Actual phase cost depends on the caller's
  action during withdrawal. G, C, floor, fraction and window all need
  independent traces. No universal two-pulse guarantee.

## Snapshot, expiry and one render conversion

Reserve **12 u64 words** of payload for bounded publication (0028),
excluding its sequence. In order: generation, highest consumed serial,
last accepted arrival, raw p low and high, raw q, last admitted p low
and high, admitted q, admission stamp, rollback count, status. Status
fits one word: 5 bits each for configured and retained interval counts,
8 for retained serial span, 5 for point count and individual bits for
serial present, arrival present, raw present, admission ever, current
admission, tied stamps, known gap, rollback, unknown loss, prior expiry, latched loss,
recovering, span eviction, armed, truncated, exhausted, out of range, short, inconsistent,
quarantined, five bits for clean-interval count and span cancellation
at bit 48 (zero-based). Update both ends of a same-version transfer
together. No other fields move. While armed the
prior window defines the retained counts. Candidate stamp and serial
are the latest arrival. Current admission is clear.
Unused bits and absent fields are zero. Event flags describe the latest
accepted serial or break. Return refusals to the writer separately.
Do not reconstruct missed edges from snapshots. Empty, primed, warming and full are derived from these fields.

Expiry is pure on a snapshot and supplied host instant. Before any
arrival return no origin. Earlier queries give zero age and a
before-arrival flag. Suppress current and held readings in that case.
Otherwise age is the unsigned difference.
Use last admitted p/q, even historical. Only a generation with no prior
admission uses 500,000,000/1. Raw timeout iff age × q > 24p. Indicate loss on timeout or latched
silence. First expired
integer age is floor(24p/q)+1. Equality remains live. Products fit
u128. Never add a deadline to a near-maximum timestamp. Expired reads
retain diagnostics and suppress the render conversion.

**Render advance** takes that read, a minimum interval count in
1..configured length and a positive integer frame duration D in
femtoseconds through 2^40 (the measured device duration or caller's
nominal duration rounded once to nearest even). Compute

    round_even(40 × D × q × 2^70 / (1,000,000 × p))

in tick codes per output frame for rendered crossings (0026).
Use the current admitted fraction only. Reject invalid settings, absent
or expired timing, insufficient count, zero result or an exact rate
above four ticks/frame before rounding. The unshifted numerator is below
2^72 and denominator below 2^102. Divide first, then obtain 70 bits
by bounded remainder doubling. Decide ties from the final remainder
and parity. No intermediate binary64 rate or rounded ns period. Caller
controls phase correction separately. Display BPM alone rounds
2,500,000,000 q/p once to binary64 nearest even.

One update uses at most 25 retained stamps, one pending point and the new observation,
using bounded sums and a single pending detector record. No allocation,
locks, clock reads, I/O or host callbacks. A snapshot read is constant
work. Report measured bytes, stack and hot-path costs before adoption.

## Comparison curves before hardware replay

These are exact model predictions rounded for presentation, with no
measurement claim. Assume constant true period P, consecutive pulses,
arrival errors e_i, no clipping, expiry or admission changes. A linear
period estimate has error sum(a_i e_i). For an endpoint difference
a_0 = −1/m, a_m = 1/m, interior weights zero. For the fit
a_i = (i−m/2)/S with S = m(m+1)(m+2)/12. In both cases bias is the
weighted mean error sum(a_i E[e_i]) and variance is aᵀ Cov(e) a.
A constant offset cancels. A linear timestamp drift adds its slope.

Independent zero-mean stamp errors of variance σ² give zero period bias
and variances 2σ²/m² and σ²/S respectively. Absolute errors bounded by
J give worst errors 2J/m and J sum(|a_i|), the latter 3J/(m+1) for
even m. A fit reduces independent noise but can amplify coordinated
errors. For bounded zero-mean period error δ with |δ| ≤ b < P, reciprocal
rate has relative bias E[δ²/(P(P+δ))] and maximum absolute relative
error b/(P−b). Conditioning on surviving windows
changes these statistics.

Synthetic stamp errors ±J, independent and equally likely. Entries are
period RMS / worst error in microseconds. For independent uniform
errors on [−J,J] divide only RMS by √3. At 120 BPM a 1 ms stamp bound
permits 0.120 ms worst period error with the 24-interval fit, about
0.576% of the period. This is not a rendered-jitter budget.

| Intervals and estimator | J 0.1 ms | J 0.5 ms | J 1 ms | J 3 ms |
| --- | ---: | ---: | ---: | ---: |
| 4 endpoints | 35.36 / 50 | 176.78 / 250 | 353.55 / 500 | 1060.66 / 1500 |
| 12 endpoints | 11.79 / 16.67 | 58.93 / 83.33 | 117.85 / 166.67 | 353.55 / 500 |
| 12 fit | 7.41 / 23.08 | 37.06 / 115.38 | 74.12 / 230.77 | 222.37 / 692.31 |
| 24 endpoints | 5.89 / 8.33 | 29.46 / 41.67 | 58.93 / 83.33 | 176.78 / 250 |
| 24 fit | 2.77 / 12 | 13.87 / 60 | 27.74 / 120 | 83.21 / 360 |

### Warming and correlated errors

For m consecutive retained intervals with equally likely independent
±1 ms stamp errors, RMS / worst period error in µs before admission.
For gaps use actual centered serials in the same weight formula.
Counts alone cannot certify accuracy.

| m | µs | m | µs | m | µs |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1414.21 / 2000.00 | 9 | 110.10 / 303.03 | 17 | 45.43 / 167.18 |
| 2 | 707.11 / 1000.00 | 10 | 95.35 / 272.73 | 18 | 41.89 / 157.89 |
| 3 | 447.21 / 800.00 | 11 | 83.62 / 251.75 | 19 | 38.78 / 150.38 |
| 4 | 316.23 / 600.00 | 12 | 74.12 / 230.77 | 20 | 36.04 / 142.86 |
| 5 | 239.05 / 514.29 | 13 | 66.30 / 215.38 | 21 | 33.61 / 136.65 |
| 6 | 188.98 / 428.57 | 14 | 59.76 / 200.00 | 22 | 31.43 / 130.43 |
| 7 | 154.30 / 380.95 | 15 | 54.23 / 188.24 | 23 | 29.49 / 125.22 |
| 8 | 129.10 / 333.33 | 16 | 49.51 / 176.47 | 24 | 27.74 / 120.00 |

At 60, 120 and 180 BPM respectively the 24-interval RMS period error
as a fraction of period is 0.067%, 0.133%, 0.200% (worst 0.288%,
0.576%, 0.864%). At 12 intervals RMS is 0.178%, 0.356%, 0.534%
(worst 0.554%, 1.108%, 1.662%). These are first-order rate errors.
Overlapping windows correlate successive results. Holding one estimated
period for a beat gives 0.666 ms RMS timing error at width 24 and
1.779 ms at 12. Measure actual integrated phase separately.

With detection disabled at 120 BPM, batch the final 2, 3, 4 or 8
arrivals at the last ideal time. Width 24 reads 118.99, 117.21, 114.87
or 104.28 BPM. Width 12 reads 116.79, 112.00, 107.06 or 104.00.
A hidden missing pulse adds one period times the affected interval
weight until eviction. Peak bias is 6% at width 24 and about 11.54%
at 12. Neither arrival batching nor omitted bytes proves a tempo change.

### Step response with the detector disabled

For a full window changing from P to R, k completed new intervals,
0 ≤ k ≤ m, the raw fit is P + (R−P)w. Each interval j from oldest
to newest has weight 6j(m+1−j)/(m(m+1)(m+2)), j starting at 1.
Summing the newest k gives **w = k(k+1)(3m+2−2k)/(m(m+1)(m+2))**.
Endpoint comparison gives k/m. Thus a clean step settles exactly at
m new pulses after the last old anchor if continuity survives. Reverse
steps use the same law in period. A linear period ramp lags the newest
interval by (m−1)/2 intervals in a full window.

| New intervals | 120→180 BPM, fit 12 | Fit 24 | 30→300 BPM, fit 12 | Fit 24 |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 120 | 120 | 30 | 30 |
| 1 | 121.33 | 120.37 | 30.92 | 30.25 |
| 3 | 127.47 | 122.13 | 35.64 | 31.48 |
| 6 | 144 | 127.07 | 54.55 | 35.30 |
| 12 | 180 | 144 | 300 | 54.55 |
| 18 | 180 | 166.13 | 300 | 119.89 |
| 24 | 180 | 180 | 300 | 300 |

The 24-interval fit takes 333.33 ms to fully settle at 180 BPM,
200 ms at 300 BPM and 12 s at 5 BPM if uninterrupted. A clean 120→180 step loses about 4.60 pulses with width 24 if
holding each pre-arrival rate through the next interval. A 1% phase
correction alone then needs about 460 pulses. In general any arrival gap
above 24 current periods causes timeout. At 120→5 BPM equality is live
but positive timing error can cross it. A sudden
1,000→5 BPM transition expires after 60 ms plus one ns, before the
first 500 ms interval ends. No fit can distinguish that initial
silence from a stopped master under this rule. Report separately as a
policy consequence. After a genuine timeout the first new pulse
leaves loss indicated. The second pulse of a valid pair admits the new
rate and clears loss without a generation change. The 1,000→5 case
therefore reads lost for one new interval. No automatic transport resume. Do not quietly extend the deadline. A clean
forecast based on a frozen estimate over horizon H accumulates
H × (1/estimate − 1/true period) pulses of rate error, excluding phase
and control corrections.

## Independent acceptance and selection

1. A separate author computes the line from all pairs of ordinal and
   timestamp differences using unbounded rational arithmetic, dividing
   the sum of paired products by the sum of squared ordinal differences.
   Independently model the retained list and expiry timeline. Compare
   exact ratios by cross multiplication, diagnostic flags, counts,
   identities, age, binary64 view bits and every transition. Check the
   step formula for all k and every window length. No shared fit helper.
2. Test 5, 30, 120, 180, 300 and 1,000 BPM, rational off-grid periods,
   both directions of every step, tiny drift, linear ramps, alternating
   speeds, pauses and restart. Generate absolute ideal instants before
   rounding to ns. Test epochs 0, above 2^53 and near u64 maximum.
   Translate the origin without changing deltas. Exhaust short traces
   of repeats, rollback, serial gaps, reset, foreign sources, duplicates,
   timeouts and reads. Check exact and fractional deadlines either side
   of equality, late polls, no pulses and new arrival after expiry.
3. At each J above use independent signs, uniform noise, worst-weight
   signs, alternating errors, bursts and correlated drift. Include
   quantization at 1 and 2 ms, simultaneous batches, known dropped
   records and hidden missing or extra pulses. Preserve rollback faults
   in a separate set. For physically ordered queues serialize arrivals
   by taking the running maximum and report resulting ties. Do not
   apply the independent-noise formula after that transformation.
4. Freeze generator, seeds, truth labels, trace provenance, tuning and
   held-out split before comparison. Compare windows 4 (control), 12,
   18 and 24, endpoint controls and independent consumer baseline
   replays. Include USB, DIN and rig cases when available. For each
   tempo, J, backend and window report signed bias, variance, RMS,
   p95/p99/max absolute period and BPM error, phase drift, saturation,
   time unavailable, step settling to 1% for four consecutive pulses,
   full replacement time, loss flags per uninterrupted hour and
   detection delay including polling. Separate truth from observation
   on unlabeled captures. Report duration and uncertainty by trace.
5. Primary metric is integrated phase drift per beat. Compare disabled
   and enabled on identical data. Report false truncations per hour,
   hidden missed pulse under jitter (truncation rate and lowest reading),
   missed steps, phase through recovery and held-out cost. Trace labels
   without a master log or simultaneous click qualify only arrival
   variation and identifiable bar-aligned steps. An independent line
   checks arithmetic only. Freeze no settings before consumer budgets.
   Exhaust short traces for loss then cable pull, one known gap then
   pull, unknown loss, 1 ns rollback, 25 arrivals 10 µs apart, ties,
   serial span 255/256, 120→5 equality, 1,000→5 recovery and first vs
   second post-timeout pulse. Exercise threshold equality, single
   outlier, missed pulse, suppressed trigger across holes, detector
   rearming and saturation. Compare render codes to exact quotient
   and remainder with half-even ties and rate limit neighbors.
   Require no current rate from the first short interval through the
   last in the disturbed 4,645-arrival witness, then check guard recovery.
   Replay high-resolution and coarse 1,000 BPM inputs. On a smooth ramp
   without correction, first-order lag integrates to roughly
   (m+1)/2 × ln(end tempo/start tempo) pulses, about 5.07 at 24 and
   2.64 at 12 for 120→180. Check measured values (about 5.05 and
   2.63 in prior simulations) against the consumer correction cap.
6. Kill mutations using absolute floating stamps, rounded expiry, inclusive
   timeout, stale basis after reset, wrong interval count, endpoints only
   and discarded ties. Run the [numerical matrix](../architecture/numerics.md)
   and allocation and cost probes when released. Replay one stream into
   both consumers. The application checks audio-rate response separately
   from estimator error. Migrate both old estimators only after acceptance.
   Reopen on unmet budgets, new timestamp semantics or startup ruling.
