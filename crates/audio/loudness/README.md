# transit-audio-loudness

Safe, allocation-free `no_std` Rust 1.90.

For raw frames at 44.1 or 48 kHz use [measurement](src/measurement.rs).
Specify every speaker in file order. Prepare the plan and size histories
with `Programme::requirements` before processing. Finish off thread.
See the [measurement evidence](docs/measurement.md) and [changes](CHANGELOG.md).

### Live measurement

On x86-64 and AArch64, prepare a plan for 1 to 16 lanes at 44.1 or 48 kHz.
Use `Live::requirements` and initialize both histories with `Word::zero()`.
The 24-hour maximum takes 13,823,744 history bytes plus 6,911,976 bytes
of scratch per reader. Use a fresh run ID. `Live::new` clears the previous
report in the slot. Keep an owned copy if you need it.

Only the writer belongs on the audio thread. The view reports the latest
complete 10 ms tick. Integrated and range histories advance every 100 ms
once their first windows close. Read off thread with separate scratch per
worker. Retry `Changed` later and check the run ID before display.

- The last frame that fits succeeds. The first refused push sets
  `reached_at` to the accepted frame count and returns `Capacity` before
  inspecting the frame. The last tick remains readable. Finish includes
  all accepted frames. Reset clears the latch.
- Before capacity, a wrong lane count or nonfinite sample ends the run.
  A change of layout would mix incompatible channel histories. Save the
  writer's error and `diagnostics().fault` for the first failing frame.
  The view returns `Invalid` without a reason. The meter retains the fault
  after hand-back. Reset before measuring again.
- Safe bounds and division checks remain in the compiled writer. The
  admitted rates give 441 or 480 frames per tick. Construction reserves
  both histories through the frame limit, and the writer checks that
  limit before appending. These invariants keep the panic paths
  unreachable for valid plans.
- Both handles borrow the meter. End both borrows before finishing or
  resetting. The [two-reader example](tests/live.rs) uses scoped threads.
  A callback requiring `'static` cannot borrow a local meter this way.
  The current API has no owned hand-back for such callbacks.

### Peak measurement

Use `PeakPlan` and `Peak` separately for the H16 **8x inter-sample peak
estimate**. Abrupt cuts and near-Nyquist signals can exceed it. Feed the
same raw frames, including any LFE lane. The estimate lags by 17.875
source frames. Call `finish` off thread to include the final response.
Read `PeakValue::estimate_dbfs` for the estimate in dBFS. See the
[peak example](tests/peak.rs) and [measured limits](docs/measurement.md#interpreting-the-estimate).

### Integrated loudness from K-weighted frames

For frames that have already passed through K weighting use the original meters.

~~~rust
use transit_audio_loudness::Integrated;

let mut meter = Integrated::new(48_000, [1.0, 1.0]).unwrap();
for _ in 0..19_200 {
    meter.push(&[0.5, 0.5]);
}
assert_eq!(meter.gated_blocks(), 1);
assert!((meter.integrated_lufs().unwrap() + 3.7013).abs() < 0.0001);
assert!(meter.reset_with_weights([1.0, 0.0]));
assert_eq!(meter.integrated_lufs(), None);
assert!(!meter.reset_with_weights([1.0, f32::NAN]));
~~~

## Offline measurement

Use [individual-block gating](docs/adr/0005-exact.md) when the caller can
supply storage. Pass K-weighted frames once. The final scan uses only the
completed block energies. Exact describes gate membership on those binary64
energies. It does not extend to sample rounding or the final logarithm.

Above 48 kHz, [BS.1770-6, Annex 1, Attachment 2](https://www.itu.int/dms_pubrec/itu-r/rec/bs/R-REC-BS.1770-6-202612-I%21%21PDF-E.pdf#page=19)
recommends high-quality conversion to 48 kHz or lower before K weighting,
or the specified low-pass response followed by rate-adjusted K weighting.
The caller supplies this processing for both meters.

The offline meter tests energy before rounding the result to `f32`. A
block just above the absolute gate can yield `Some(-70.0)` offline while
the live meter rejects it because it rounds to −70 LUFS before gating.

~~~rust
use transit_audio_loudness::{ExactIntegrated, required_blocks};

let frames = 19_200;
assert_eq!(required_blocks(48_000, frames), Some(1));
let mut storage = [0.0];
let mut offline = ExactIntegrated::new(48_000, [1.0], &mut storage).unwrap();
for _ in 0..frames {
    offline.push(&[1.0]).unwrap();
}
assert_eq!(offline.finish(), Ok(Some(-0.691)));
~~~

Check the frame count, byte budget and conversion to usize before
allocating. At 48 kHz allow 287,976 bytes per hour-long programme and
6,911,976 bytes for 24 hours. A missing slot fails the whole measurement,
even for silent blocks. Restart with adequate space. Never report a
truncated result. Measure costs with
`cargo run --release -p transit-audio-loudness --example exact_cost`.

Both meters use four rounded steps per block. For integral 100 ms
steps use a sample rate divisible by ten.

## Live measurement

Supply already K-weighted samples. Choose energy weights for the channel
layout. For example, use `[1.0, 1.0, 1.0, 0.0, 1.41, 1.41]` for L, R, C,
LFE, Ls, Rs. Nonfinite samples contribute zero. Each 400 ms window advances
by 100 ms. No partial window is emitted at the end.

Read at display cadence or cache the result by `gated_blocks()` within
one measurement. Invalidate the cache after any successful reset or meter
replacement. Cache `None` too. The count tracks the absolute gate only.
The relative gate uses 0.05 LU bin centers. If it reaches or exceeds the
highest center (about +19.975 LUFS), even a positive count gives `None`.
This can happen when the loudness of the accepted blocks' mean energy
reaches about +29.975 LUFS.

At capacities above eight, the meter skips trailing zero-weight lanes
during sample accumulation.
Interior zero weights retain their place in channel order. A frame with
no weighted lanes still advances time. See the [proof](docs/adr/0004-weighted-prefix.md).

On a layout change, reset the upstream filters and call
[`reset_with_weights`](docs/adr/0003-weight-reset.md) with finite,
nonnegative weights. Set unused channels to zero weight. Success clears
all history even for identical weights. Failure returns `false` and leaves
the entire measurement intact. Use `reset()` to keep the current weights.
Both successful resets clear 1,800 bins in place without allocation.
Construct a new meter for a different sample rate or channel capacity.

The compiler can process [independent channel energies](docs/adr/0002-channel-energy.md)
in parallel. Each sum keeps its original frame order.

Allow at least 28,800 bytes for histogram storage alone. Check the size of
`Integrated<N>` for the target and prepare outside the callback. Avoid
construction or large moves on a small stack. The only direct dependency is
`transit-math-portable` for the reproducible base-10 logarithm.

Independently implemented from the [numerical contract](docs/adr/0001-contract.md).
Use round-to-nearest ties-to-even and gradual underflow. Run
`cargo test -p transit-audio-loudness --locked` in the workspace.

MIT OR Apache-2.0. See the packaged `NOTICE` file.

[Count nonfinite inputs](docs/adr/0007-observe.md) independently of the
energy calculation. The count includes excluded channels.

~~~rust
use transit_audio_loudness::{Integrated, ExactIntegrated};
let mut live = Integrated::new(48_000, [1., 0.]).unwrap();
let mut log = [0.];
let mut exact = ExactIntegrated::new(48_000, [1., 0.], &mut log).unwrap();
let frame = [0.5, f32::NAN];
assert_eq!(live.push_with_report(&frame), 1);
let (count, result) = exact.push_with_report(&frame);
result.unwrap();
assert_eq!(count, 1);
~~~
