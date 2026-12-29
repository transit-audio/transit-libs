# 0006 · Measurement from unweighted audio

Extends [0001](0001-contract.md) and [0005](0005-exact.md). Both older
interfaces keep their weighted inputs and historical results. The new
profile never uses a histogram. Existing monitors can migrate explicitly
after qualification. No automatic pin change.

## Decision

Measure programme loudness and estimate inter-sample peaks from raw frames.
Accept 44100 and 48000 Hz,
one to sixteen ordered rendered speakers. Reject other rates until a
separate decision after native qualification. Choose conventional roles
or attest geometry and supply a bounded custom power weight. Counting
channels cannot identify a subwoofer. Inspect even excluded inputs.
Nonfinite input invalidates a run. Distinguish incomplete, no signal,
gated out and measured results. Keep unavailability as a separate error.

Process canonical binary32 input through the fixed binary64 shelf and
high pass. Zero subnormal inputs and states below 2^-300. Sum weighted
squares in lane order. Use independent 10 ms and 100 ms sums. Measure
400 ms and 3 s cells every tick. Apply the individual integrated and
range gates every 100 ms at their respective window lengths, using
exact scaled integer comparisons at finalization. Default to complete
windows. A separately named offline comparison extends only range with
1.5 seconds of zero input. Use a fixed ordered log series for presentation.
Changing filter words, arithmetic order, floors or windows changes the
measurement definition.

Caller storage and typed slots keep working memory explicit. Offline
finalization can reorder power history. Live retains up to 24 hours in
append-only atomic words. Publish coherent ticks without waiting, copy
on a worker and gate there. Expose the run identity and capacity latch.
Report estimated 8x inter-sample peaks separately on all source lanes,
including LFE, with an independent drain. Express the estimate in dBFS
using `PeakValue::estimate_dbfs` and `InterSamplePeakEstimateDbfs`.
The name reflects the limits of finite interpolation. No clipping guarantee.

## Alternatives and verification

Bin rounding can discard an entire quiet section or give no result on
over-range material. Narrower bins move the discontinuity. Exact gating
costs two histories and worker scratch. A perpetual exact log would
violate bounded storage. Keep the caller responsible for source tap,
clock, role assignment, reporting and restart.

Check independent energy, rank and peak fixtures, malformed frames,
exact equality and neighbors, lifecycle, concurrent publication and
reset. Require native word agreement, generated arithmetic checks,
resource and quiet-machine evidence before landing. Reopen for a new
rate, target, peak method, consumer cost conflict or incompatible
accuracy finding. No production dependency changes.
