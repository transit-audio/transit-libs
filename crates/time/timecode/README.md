# transit-time-timecode

Convert signed sample positions, frame numbers and elapsed timecode labels
using integer arithmetic. Requires Rust 1.90. No dependencies, heap or standard
library are required.

~~~rust
use transit_time_timecode::{Error, Rate};

let rate = Rate::Fps29_97Drop;
assert_eq!(rate.frame_at(3_203, 48_000), Ok(1));
assert_eq!(rate.first_sample(2, 48_000), Ok(3_204));

let mut label = rate.label(1_800);
assert_eq!((label.minutes, label.seconds, label.frames), (1, 0, 2));
assert_eq!(rate.frame_number(label), Ok(1_800));
label.frames = 0;
assert_eq!(rate.frame_number(label), Err(Error::SkippedLabel));
~~~

Use `frame_at` for display and `first_sample` to locate the beginning of a
frame. Sample rates range from 8,000 to 768,000 Hz inclusive. An unrepresentable
start returns `Error::Overflow`. Drop-frame numbering skips labels only.
Elapsed hours can exceed 23. Apply session offsets and format text separately.

Independently implemented from the [integer contract](docs/adr/0001-boundaries.md).
Run `cargo test -p transit-time-timecode` for the boundary tests.

Measure all four operations together with
`cargo bench -p transit-time-timecode --bench conversion`. Each iteration
maps a sample to its frame, encodes and decodes the label, then locates
the first sample of that frame. The benchmark uses signed positions at
48,000 Hz. Report the host and load with the results.

MIT OR Apache-2.0. See the packaged `NOTICE` file.
