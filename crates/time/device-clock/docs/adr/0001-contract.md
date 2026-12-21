# 0001 · Device clock measurement

## Scope

Estimate a local relation between one device stream and host monotonic
time. A recording latch depends on the offset as well as the rate.
Keep the existing two-line model for the first compatibility profile.
Changing the estimator while moving it would obscure placement changes.
This decision defines acceptance criteria. It makes no hardware accuracy
or implementation claim.

## Evidence and identity

Use the observation semantics of Transit e55aa592, in
`crates/audio-backend/src/time.rs` and `crates/playback/src/device_clock.rs`.
Use one fit per caller-supplied generation, domain and direction. Never
assume input and output share a rate. The caller supplies a common host
origin and fences obsolete snapshots even across breaks within a generation.
An immutable map can reject a mismatched key but cannot detect an unseen
restart. Each successful fit advances a checked revision.

Accept the first device ordinal (u64), frame count and nominal Hz (u32),
host callback ns (u64), signed backend callback and first-frame ns (i64),
quality, optional source offset uncertainty in ns and a discontinuity
flag. Preserve negative backend offsets, missing uncertainty and provenance.
Never upgrade a synthesized timestamp to a hardware measurement.

## Update outcomes

[0002](0002-arithmetic.md) supersedes the step eligibility rule below
for arithmetic and revision failures.

Validate before thinning. Report the update separately from map availability.

| Condition in evaluation order | Effect |
| --- | --- |
| Foreign key | Count and ignore. Keep the current fit. |
| Empty, ordinal end overflow, rate outside 8,000–768,000 Hz, invalid stamp, input frame after callback or output frame before callback in backend time | Count invalid and clear. Only stamp quality `Invalid` with the flag declares an acquisition break. |
| Ordinals overlap or regress | Count reordered and refuse without clearing. A gap alone does not prove a device dropout. |
| Non-increasing host time, nominal rate change or disallowed backend backstep | Count discontinuity and clear. Equal backend ticks are permitted. Two consecutive backend estimates tolerate a backstep of at most 2 ms. |

Keep at most 64 points. Replace the previous tail if it is less than
4 ms after the penultimate point. If still full, evict the oldest.
Append the new point. Require three points and 100 ms of host span.
Preserve warmup as a distinct outcome. On a failed fit beyond warmup,
test the newest four points for an internally consistent step, with
separate line residuals combined as below. The step test alone waives
the minimum span. If it passes, count a discontinuity, withdraw the map,
retain those four and retry once with the normal span requirement.
A final failure other than warmup counts as a rejected fit and withdraws
the map but retains the bounded history. Keep the failure cause distinct
from a confirmed stream break. No new point rejection or hold policy.
Saturate diagnostic counters. Invalidation count is the saturating sum
of invalid observations and discontinuities.

## Numerical profile

For each line subtract the first point in wide signed integer arithmetic.
Fit backend frame ns against ordinal and host callback ns against backend
callback ns. In observation order compute binary64 means, then accumulate
the sums for `slope = Σ(dx × dy) / Σ(dx × dx)`, where dx and dy are
the local coordinates minus their respective means. Compute the local
intercept as `mean_y − slope × mean_x`. Reject zero
spread and nonpositive or nonfinite slopes. Preserve operation order
without fusion. Guard local line coordinates, differences between backend
origins, paired estimate offsets, inverse host deltas and rounded-delta
inputs at absolute magnitude 2^40 in their respective units.

Let F and H be the first ordinal and host time, b and c the first backend
frame and callback times. For local line intercepts u and v and slopes
s and t respectively, the period p is s × t and the offset a is
v + t × ((b − c) + u). Require both p divided by the nominal period
and t in [0.995, 1.005]. Reject residual above 2 ms.

- Order usable quality from worst to best as arrival, backend estimate,
  measured. Only when the worst retained quality is backend estimate,
  take the maximum over **all** retained pairs of
  `abs(((host − H) + t × (backend_frame − backend_callback)) − (a + p × (ordinal − F)))`.
  This accounts for shared timestamp error.
- For arrival or measured as the worst quality, add the maximum absolute
  host-line residual to t times the maximum absolute frame-line residual.
  Use this sum for step detection
  even for estimates.
- Preserve the maximum source offset uncertainty only if every observation
  is measured and every bound known. Neither statistic bounds physical
  error. Every successful read carries identity, revision, quality, span,
  age, residual, source uncertainty and conversion uncertainty. Return
  unknown when bias, drift or numerical error cannot be bounded.

## Reads

Keep the compatibility horizon T at 100,000,000 ns. Check key first,
then read time in [last host callback, last host callback + T], inclusive.
Report stale outside that interval. Frame coverage runs from F through
last first ordinal + last frame count + ceil(T / p), inclusive.
Report projection separately from age.

| Query | Result | Coverage check |
| --- | --- | --- |
| Ordinal f | H + round(a + (f − F) × p) | Before conversion |
| Host ns h | F + round(((h − H) − a) / p) | After rounding |

Round signed local deltas half away from zero before adding the integer
origin. At origin 100 a delta of −0.5 gives 99. Keep arithmetic failure
separate from wrong clock, stale, outside coverage, warmup and absent
map. Check endpoints and integer results for overflow. Never saturate a
conversion. Retain the original event timestamp separately. For the
transport consumer also compare the positive period in femtoseconds,
computed by multiplying p by 1,000,000 then rounding to nearest,
with exact halves rounded up.

Fit off the callback. Immutable reads require constant work without
allocation, locking, waiting, retries or reclamation. The caller controls
publication, retention of committed answers and recovery.

## Qualification and reopening

Compare exact outcomes and floating bits against frozen replays. Check
accuracy separately with independently calculated affine examples, large
epochs, signed local ties, adjacent horizon and coverage values, repeated
backend ticks, discontinuities and drift. Exercise missing and zero source
uncertainty separately. Check bounded storage and work on native targets.
Reopen before changing placement, error semantics, limits or arithmetic.
