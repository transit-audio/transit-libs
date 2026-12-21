# Device clock stream replay

This offline checker takes one directory of matching `NAME.trace` and
`NAME.expected` files in `transit-device-clock-replay/1` format. It uses
only the public [device clock](../../crates/time/device-clock/README.md)
API and the Rust standard library. Keep fixtures external. Use the frozen
pair set from the same revision for each comparison.

From the workspace root, with a native Rust toolchain and the default
Cargo target directory, set `REPLAYS` to the fixture directory and run

```sh
cargo build --locked --release -p transit-time-device-clock
lib=target/release/libtransit_time_device_clock.rlib
rustc --edition=2024 -Dwarnings -O tools/device-clock-replay/main.rs \
  --extern transit_time_device_clock="$lib" -o target/replay
target/replay "$REPLAYS"
rustc --edition=2024 -Dwarnings --test tools/device-clock-replay/main.rs \
  --extern transit_time_device_clock="$lib" -o target/replay-control
target/replay-control
```

The control deliberately changes the sign of zero and a later field.
It requires the comparator to identify the first difference. On a stream
mismatch the checker exits unsuccessfully and reports the case, sequence,
stream, record kind, first differing field and both records. It verifies
case and source headers, rejects orphan files and prints per-kind totals.
Check the final case count and source revision against the intended set.
A missing pair cannot be detected when both files are absent.

## Coverage

The driver processes events in sequence order. It models a 128-entry lane
per stream, advancing the ordinal even for lost and dropped offers. Each
step drains the pending observations in order. Each read selects a valid
publication. Conversions use the snapshot held at the last read, including
across a close. A missing snapshot differs from a failed conversion.

- Compare every stream record, including fit outcome, surviving revision,
  all published map fields, counters at reads and exact conversion results.
  Compare binary64 fields as hexadecimal bits. Preserve signed timestamps
  and distinguish unknown uncertainty from a reported zero.
- Match the earlier outcome vocabulary. An acquisition break appears as
  invalid. Zero spread also maps to invalid. Rate, slope and residual
  rejections appear as discontinuities. Revision overflow maps to arithmetic
  failure. These projections cannot verify every detailed rejection cause.
- Separately check the acquisition flag, snapshot absence versus warmup,
  fitted count, span and observed ordinal. On successful conversions check
  carried map information, age, projection beyond the last observed first
  frame and unknown conversion uncertainty. These are consistency checks
  under the [contract](../../crates/time/device-clock/docs/adr/0001-contract.md),
  since the older format omits these fields.

Treat `daw.render` as a snapshot read. Skip all other DAW events and oracle
lines, the step pin and the settled flag. The caller must still verify
placement, fallback, quality labels, queue synchronization and publication
lifetime. The model assumes contiguous callback ordinals with explicit
loss records, distinct stream names and no ordinal exhaustion. It does
not qualify arbitrary malformed traces, realtime costs, hardware accuracy
or the numerical correctness of the frozen reference.
