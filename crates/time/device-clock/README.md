# transit-time-device-clock

The [measurement contract](docs/adr/0001-contract.md) covers conversion
between device frame ordinals and monotonic host timestamps. The caller
supplies observations and keeps control of stream lifetime and recovery.

Fit one stream off the audio thread. Publish an immutable snapshot to
readers using the application's existing mechanism. Pass the current
stream key and host time on every read. Fence old snapshots when the
stream restarts, even if its nominal rate stays the same.

~~~rust
use transit_time_device_clock::{Direction, Estimator, Key, Observation, Quality};

let key = Key { generation: 1, domain: 7, direction: Direction::Output };
let mut fit = Estimator::new(key);
// A 48 kHz stream with a two millisecond presentation delay.
for i in 0..=10_u32 {
    let elapsed = i64::from(i) * 10_000_000;
    fit.update(Observation {
        key,
        first_frame: u64::from(i) * 480,
        frames: 480,
        nominal_hz: 48_000,
        host_ns: 1_000_000_000 + elapsed as u64,
        backend_callback_ns: elapsed,
        backend_frame_ns: elapsed + 2_000_000,
        quality: Quality::BackendEstimate,
        source_uncertainty_ns: None,
        discontinuity: false,
    });
}
let map = fit.snapshot().unwrap();
let when = map.frame_to_host(key, 4_800, 1_100_000_000).unwrap();
assert_eq!(when.value, 1_102_000_000);
assert_eq!(when.conversion_uncertainty, None);
~~~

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
