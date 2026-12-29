# transit-audio-resample

Read fractional positions from mono, planar or interleaved audio. For a
48 kHz source played at 44.1 kHz, compute each position from its output index.

~~~rust
use transit_audio_resample::{SincTable, TABLE_LEN, read, read_frame};

let mut values = [0.0; TABLE_LEN];
let mut deltas = [0.0; TABLE_LEN];
let table = SincTable::prepare(&mut values, &mut deltas);
let input = [1.0, 0.25, -0.5, 0.0];
let rate = 48_000.0 / 44_100.0;
let output: [f32; 4] = core::array::from_fn(|i| read(&table, &input, i as f64 * rate, rate));
assert!(output.iter().all(|sample| sample.is_finite()));
assert_eq!(read(&table, &input, 1.0, 1.0), 0.25);

// Borrow complete left/right pairs without copying the samples.
let samples = [1.0, -1.0, 0.25, -0.5];
let (stereo, remainder) = samples.as_chunks::<2>();
assert!(remainder.is_empty());
let mut frame = [0.0; 2];
read_frame(&table, stereo, 1.0, 1.0, &mut frame);
assert_eq!(frame, [0.25, -0.5]);
~~~

For stereo, both a slice of `[f32; 2]` and `Interleaved` borrow the same
samples without copying. A trailing unpaired sample stays in the remainder.
Both sources return zero for missing frames and channels. Use `Interleaved`
when the channel count is determined at runtime.

Performance depends on the rate and target. Compare both layouts with
`cargo run --release --example reader_bench` and repeat with
`-- --interleaved`. The example reports minimum, median and median
absolute deviation in ns per output frame. Margin is the clip budget
minus the median clip time. Record CPU load before and during each run.

Prepare both arrays once outside processing. Reserve 65,544 bytes in caller
storage. Avoid stack placement on small devices. The view borrows both arrays
and can be shared across channels and streams. No heap or standard library
is required. Custom frame sources must also avoid blocking and allocation
for real-time use.

Positions are in source frames with magnitude at most 2^50. The rate is
source frames per output frame in (0, 32]. Invalid positions or rates give
silence. Slice sources read zero outside their extent. Samples are unbounded
f32 amplitudes with no clipping or nonfinite filtering. Use finite input
for audio. Allow 16 × max(1, rate) source frames of look-ahead. Use the
direct index at unity rate and integral positions to preserve raw sample bits.

Requires Rust 1.90, IEEE round-to-nearest ties-to-even and gradual underflow.
See [the reader decision](docs/adr/0001-reader.md) for measured bounds.

Finite input can still overflow the accumulation. A peak of at most
f32::MAX / 128 is [sufficient](docs/adr/0008-status.md). No limit is applied.
Use the reporting read to detect contaminated input or arithmetic overflow.
On either fault discard the frame and choose a response in the caller.
Use accepts separately to check coordinates.

~~~rust
use transit_audio_resample::{Mono, ReadStatus, SincTable, TABLE_LEN, read_frame_with_status};
let mut values = [0.; TABLE_LEN];
let mut deltas = [0.; TABLE_LEN];
let table = SincTable::prepare(&mut values, &mut deltas);
let mut out = [0.];
let status = read_frame_with_status(&table, &Mono(&[1.]), 0., 1., &mut out);
assert_eq!(status, ReadStatus::Finite);
assert_eq!(out, [1.]);
~~~

## Source and license

Adapted from the [Transit fractional reader](https://github.com/transit-audio/transit/tree/bb7ccf56619dc34f5ad1c6dfa6c91591b1712aed/crates/resample).
Transit Libraries maintains the reader, its numerical tests and benchmarks.

MIT OR Apache-2.0. See the packaged `NOTICE` file.
