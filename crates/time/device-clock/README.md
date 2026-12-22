# transit-time-device-clock

The [measurement contract](docs/adr/0001-contract.md) covers conversion
between device frame ordinals and monotonic host timestamps. The caller
supplies observations and keeps control of stream lifetime and recovery.

Fit one stream off the audio thread. Publish an immutable snapshot to
readers using the application's existing mechanism. Pass the current
stream key and host time on every read. Fence old snapshots when the
stream restarts, even if its nominal rate stays the same.

## Handle a gap in device timestamps

This example simulates a 48 kHz output stream with 128-frame buffers
and a 2 ms presentation delay. It needs no audio device. The worker
receives timestamps for the first 40 callbacks, then misses 38.

~~~rust
use transit_time_device_clock::{
    Direction, Estimator, Key, Observation, Quality, ReadError, Update,
};

let key = Key { generation: 1, domain: 7, direction: Direction::Output };
let callback = |i: u32| {
    let first_frame = u64::from(i) * 128;
    // Derive each timestamp from the frame count to avoid accumulating rounding error.
    let elapsed = first_frame * 1_000_000_000 / 48_000;
    Observation {
        key,
        first_frame,
        frames: 128,
        nominal_hz: 48_000,
        host_ns: 1_000_000_000 + elapsed,
        backend_callback_ns: elapsed as i64,
        backend_frame_ns: elapsed as i64 + 2_000_000,
        quality: Quality::BackendEstimate,
        source_uncertainty_ns: None,
        discontinuity: false,
    }
};

let mut fit = Estimator::new(key);
for i in 0..=39 {
    fit.update(callback(i));
}
let map = fit.snapshot().unwrap();
let last = callback(39);
let when = map.frame_to_host(key, last.first_frame, last.host_ns).unwrap();
assert_eq!(when.value, last.host_ns + 2_000_000);
assert_eq!(when.conversion_uncertainty, None);

// The next observation arrives 104 ms later. Even a covered frame is stale.
let next = callback(78);
assert_eq!(map.frame_to_host(key, last.first_frame, next.host_ns), Err(ReadError::Stale));
assert_eq!(fit.update(next), Update::Fitted);
let fresh = fit.snapshot().unwrap();
assert!(fresh.frame_to_host(key, next.first_frame, next.host_ns).is_ok());

// A declared acquisition break clears the fit. Stop using earlier snapshots.
let lost = Observation { quality: Quality::Invalid, discontinuity: true, ..callback(79) };
assert_eq!(fit.update(lost), Update::AcquisitionBreak);
assert_eq!(fit.snapshot(), Err(ReadError::Absent));
assert_eq!(fit.update(callback(80)), Update::Warmup);
assert_eq!(fit.snapshot(), Err(ReadError::Warmup));
for i in 81..118 {
    assert_eq!(fit.update(callback(i)), Update::Warmup);
}
assert_eq!(fit.update(callback(118)), Update::Fitted);
~~~

The gap leaves the old fit in place. A coherent observation can restore
fresh readings immediately. An explicit break discards the history.
The estimator needs at least three retained points spanning at least
100 ms before it can fit again. At this cadence, callback 118 is the
first opportunity after restarting at 80.

A successful conversion locates an event on the fitted line. It does
not certify capture or presentation latency. A constant dispatch delay
can leave zero residual. Keep the original timestamp and the result used
for placement. Later fits may give different answers.

The compatibility profile uses a 100 ms read horizon. Check the update
outcome separately from snapshot availability. An overlapping observation
is refused while the previous fit survives. A missing snapshot, a stale
read and an out-of-coverage query have different meanings. The caller
chooses whether to wait, drop the event or use another time source.

[Arithmetic and revision failures](docs/adr/0002-arithmetic.md) withdraw
the map and report rejection. They do not initiate clock-step recovery.

## Recovery after a rejected fit

The legacy estimator could discard all but four points, report warmup
or immediately publish a replacement. Here an arithmetic failure retains
the window. The interval without a usable map can be longer. A caller
may use its warmup wait and fallback policy while retaining the rejection
cause. Do not replay the legacy restart or move committed placements.

On rejection, `Estimator::snapshot()` returns `Err(ReadError::Absent)`.
Withdraw publication and fence earlier pins before another placement.
The invalidation count alone misses rejections. An immutable copy has
no connection to the estimator. Given the same key, it can still answer
covered queries through its inclusive deadline (last observation plus
100 ms). One nanosecond later it returns `Stale`. The application must
check that the publication is still current even within one generation.

After the last bad observation, count accepted appends that do not
replace a tail. Each advances the 64-point window by one. By 64 such
appends all older points have left, whether one or many were bad.
This guarantees a fit only if the new stream is coherent, its thinned
window satisfies all fit and range checks, no further breaks or model
step recoveries occur and a revision is available. A later step can
restart the minimum span requirement. The 62 intervals before the last
interval in a full window are each at least 4 ms, exceeding the required
100 ms in total.

The estimator replaces the previous tail if it is less than 4 ms from
its predecessor. With spacing of at least 4 ms across the transition
and thereafter, 64 accepted observations suffice. A first gap of 1 ms
followed by 4 ms gaps can take 65. Regular 1 ms gaps can take 253.
There is no fixed elapsed-time guarantee for irregular input.
See the [recovery tests](tests/pins.rs).

For gaps of at least 4 ms throughout, allow up to 89 good observations
if old points can also trigger a model step. After 64 only good points
remain. Another 25 intervals supply at least 100 ms even after a late
restart. This conservative bound assumes uninterrupted input and that
every all-good window with sufficient span fits within the numerical
and model limits. A test with a late residual step recovers on good
observation 85 at 4 ms spacing.

An initial arithmetic rejection costs at most one fit over 64 points.
For any update, only a model failure can add a four-point step probe
and at most one four-point retry. Recovery never loops over retries.
Eviction cannot fix a permanently unrepresentable deadline. Revision
exhaustion is permanent for that estimator. Fence old publications and
start a new stream identity before restarting with a fresh estimator.
