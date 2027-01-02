# Can the follower stay available more often?

**Keep both existing profiles unchanged.** Three isolated experiments
each produced new current tempo errors over 5% on identical inputs.
None qualifies across both controls and jitter under either scoring rule. Hardware confirmation is still needed before proposing
an admission change.

## What changed in the experiment

Run `python -B crates/midi/clock/examples/admission.py` from the workspace
root with Python 3.10+ and rustc on PATH after the
[stamp study](characterization.md). Add `--write` to regenerate tables.
The script copies this crate's source to a temporary directory and
appends the trial and scorer to the source module there. It compiles
with optimization and checked overflow. Private access permits branching
the fit at an observation without editing the estimator, publishing
an API or introducing a parallel fit implementation. This evaluates
decisions at Clock arrivals only. The snapshots inside an experiment
are scratch state and are never serialized. No realtime cost claim.

* Base runs the unchanged source for each setting. Every variant uses
  the same ordered messages. The source still counts both members of
  a pair. A timing exclusion never supplies a new phase pair.
* Keep and remove each exempt a single equal stamp. Require a current
  full 12-interval line before and after the first member, no pending
  step, no loss or expiry and 24 clean intervals since a violation
  (initially eligible once full). Keep retains the first point. Remove
  rolls back to the fit and admission preceding both points. Neither
  can retract a reading already returned. Keep the actual arrival and
  serial for the next floor comparison, fit against the original serial
  distances and disable step initiation across the hole. Nonzero short
  intervals still quarantine. There is no exemption during recovery.
* Third applies only with the trigger enabled. While an unconfirmed
  residual is pending, report the previous period only within its
  original lifetime. Suppress the new phase point. Keep the longer line
  in parallel, with detection off. On inconsistent growth use that
  line. After a native truncation require a third interval on the same
  side of the previous period as the first two with max minus min at
  most one quarter of min. Otherwise return to the longer fit. No
  timing exemptions apply. This trial pays for a scratch copy of a
  whole fit. A bounded production design would need separate review.

## Controls

[208 deterministic inputs](../examples/admission-controls.csv) each
run seven ways. Steady, ties, startup, constant batches, extra pulses,
rollback, late delivery and omissions span six rates. The first
disturbance normally spans zero-based slots 96 and 97. A late tie
uses the second pulse's time for both, early uses the first. Positive
tie amount means recurrence in Clocks. Extra inserts one pulse at
the stated ns after slot 96. Known preserves serial distance, hidden
does not, loss also reports unknown pulse loss. A loss can invalidate
position entirely. Count delta is only the last serial minus ideal
count, including when position is unavailable.

Clean steps from 120 BPM and steps across each type of tie test both
signs at 1%, 5%, 20% and also double speed. Half and settle count
Clocks from the change, starting at one. Half requires crossing the
midpoint. Settle starts four consecutive current readings within 1%.
Zero means absent or inapplicable. No missed crossings. No additional
delay beyond two Clocks at 1% or one otherwise. Ramps follow the same
quadratic as the stamp study. Peak absolute tempo error in ppm and
equivalent lag in ms (micro-BPM divided by 1,000 times absolute slope)
had **zero added lag** for every variant. The three 100 BPM stall
probes straddle 600 ms by one ns. Count stalls and first stall at
the Clock revealing expiry, including expiry during delayed delivery.

**A duplicate message can look like a shared stamp.** With an extra
serial at zero delay, both line exemptions reported 12 current readings
over 1% wrong, including ten over 5%, at every rate. They missed only
startup. The frozen line missed 25 including startup and had no such
errors. The ordinal advances one pulse too far. An isolated late tie
with the correct count is different. At 120 BPM keep raised the number
outside 1% from one to ten. Remove kept it at one. Both restored 24
readings. Under a +20% step at the tie, remove gave nine readings
outside 5% versus none during the frozen line's withdrawal. Eight
already occur on the ordinary untied step. Most of this is normal
step lag. Every-sixth ties kept defeating recovery.

## Independent seed populations

[Development](../examples/admission-development.csv) uses 0–499 and
[reserved](../examples/admission-reserved.csv) uses 10000–10499,
fixed before comparing outcomes. The original witness seed is outside
both. Each profile and variant receives 100 jitter cells of 500 runs
of 768 Clocks. The development baselines must reproduce the bulk study's
missing totals and longest gaps. At 120 BPM, Gaussian 5 ms on the
development line produced 1,016 intervals below the floor including
566 ties. Disabling detection cannot undo these withdrawals.

The original rule rejected a cell if more delivered Clocks have current tempo over 1%
wrong than in its base, or **any** matched pulse newly exceeds 5%.
At 120 BPM, Gaussian 5 ms on reserved seeds, third reduced missing
readings from 185,555 to 24,922 of 384,000. It introduced 3,251 new
severe errors. Total severe errors nevertheless fell from 14,622
to 6,408, a net decrease of 8,214. Summed across the entire grid:

| Profile | Trial | Failed cells development / reserved | New severe errors reserved | Fewer missing reserved |
| --- | --- | ---: | ---: | ---: |
| Line | Keep | 5 / 5 | 5,420 | 115,335 |
| Line | Remove | 5 / 5 | 3,630 | 115,335 |
| Trigger | Keep | 5 / 5 | 682 | 5,181 |
| Trigger | Remove | 5 / 5 | 546 | 5,319 |
| Trigger | Third | 38 / 40 | 43,598 | 1,444,792 |

First admission never changed on matched inputs. No jitter run stalled.
Stall counts and detection indices matched on controls.

### Reading the tables

* N counts deliveries. Missing includes startup. Longest is consecutive
  missing Clocks. First and accurate sum one-based indices of admission
  and the first of four accurate readings over runs, zero when absent.
  Never accurate counts runs without four. First changes counts runs
  differing from base. Degraded counts runs ending without a current
  estimate after at least two ties. Short includes ties. Exceptions
  count exempted pairs or tentative holds started.
* Bad1 and bad5 count current readings over the named percentage of
  ideal BPM (rounded to micro-BPM for ramps). New5 counts bad5 where
  base was absent or within 5%. Bad pct divides bad1 by deliveries,
  conditional pct by current readings. Deltas subtract the base counts.
* Beats counts 24 consecutive current periods spanning 24 ideal slots.
  Beat ns is the maximum absolute difference between their sum and
  master elapsed ns, zero if no windows. Individual periods round to
  nearest ns with half up and master instants to nearest ns. Allow
  13 ns for this metric's rounding. It does not measure audio latency.

## Conditional accuracy and step deadlines

[Re-scored cells](../examples/conditional.csv) retain the original
rule and compare both error shares among **current** readings using
exact cross products. Worsening either share fails. No current readings
means undefined, marked with a dash. Report availability and both raw
counts alongside. The table counts cells that failed either conditional
comparison, with original failures in parentheses.

| Trial | Controls / 208 | Development / 100 | Reserved / 100 |
| --- | ---: | ---: | ---: |
| Line keep | 43 (43) | 2 (5) | 2 (5) |
| Line remove | 30 (30) | 0 (5) | 0 (5) |
| Trigger keep | 12 (12) | 3 (5) | 3 (5) |
| Trigger remove | 12 (12) | 1 (5) | 1 (5) |
| Trigger third | 28 (28) | 28 (38) | 30 (40) |

Line remove restored 115,335 reserved readings without a worse
conditional share in any jitter cell. It still fails six duplicate,
twelve periodic tie and twelve tied-step controls. This rules out
unconditional deployment of this exemption. It does not settle
whether an isolated tie on a stable line can be handled safely.

Reject a current stale pre-step tempo beyond the response deadline
regardless of average accuracy. Deadline is the matched base halfway
index plus two for a 1% step and one otherwise. Late flags a missing
or late crossing. A timely crossing alone cannot prove that an old
value never reappeared. Third deliberately presents the old slope as
current for two observations on large changes, including doubling.
Its doubling crossing at three meets the deadline. Reject the old
reading policy separately from crossing time. No trial passes even
the conditional accuracy gate on all controls.

After building the release examples, run this command to check both
the rescoring and the noisy step table. Use `--write` to regenerate.

~~~sh
python -B crates/midi/clock/examples/response.py target/release/examples/steps
~~~
