# transit-audio-file-aiff

Inspect file structure without decoding sound, read interleaved frames into
caller storage or export a new file to a seekable destination. The library
uses safe Rust without allocation. It shares [source observations](docs/adr/0005-source-report.md) with PCM.

**Under qualification.** See the [interchange results](docs/adr/0001-contract.md#interchange-results)
for the encodings tested with an independent producer and reader.

On input, AIFF-C [`in24` and `in32`](docs/adr/0004-integer-tags.md) carry
signed big-endian PCM. The declared width must match the identifier.
For example, `in24` with a 16-bit declaration is malformed. The reader
keeps the identifier and returns signed codes. Export formats are unchanged.

## Export one stereo frame

This example writes signed 24-bit codes at 48 kHz. The two samples take six
bytes. With the header the finished file is 60 bytes. The fit query checks
the limits before the first write.

~~~rust
use std::num::NonZeroU32;
use transit_audio_file_aiff::{Format, Limits, Sample, Sink, SizeMode, Writer};

struct Buffer([u8; 128]);

impl Sink for Buffer {
    type Failure = ();

    fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, ()> {
        let start = usize::try_from(offset).map_err(|_| ())?;
        let end = start.checked_add(bytes.len()).ok_or(())?;
        self.0.get_mut(start..end).ok_or(())?.copy_from_slice(bytes);
        Ok(bytes.len())
    }
}

let limits = Limits {
    extent: 128, inspected: 72, skipped: 0, chunks: 2,
    metadata_bytes: 0, descriptors: 0, requests: 0,
    channels: 2, frames: 12, block_bytes: 72, scratch: 72, work: 160,
};
let mut writer = Writer::new(
    Buffer([0; 128]), Format::Aiff24, 2, NonZeroU32::new(48_000).unwrap(),
    SizeMode::Strict, limits,
);
let planned = writer.fit(1).expect("one stereo frame fits");
writer.begin().unwrap();
let frame = [Sample::Signed(-500), Sample::Signed(500)];
// Retry the same frame with enough scratch space.
assert!(writer.append(2, 1, &frame, &mut [0; 5]).is_err());
assert!(writer.finish().is_err());
writer.retry_append(0, 2, 1, &frame, &mut [0; 6]).unwrap();
let size = writer.finish().unwrap();
assert_eq!(planned, size);
let buffer = writer.into_inner();
let file = &buffer.0[..size.bytes as usize];
println!("Encoded {} frame in {} bytes", size.frames, file.len());
~~~

An admitted append examines the entire block, even on a sample error.
It charges the full encoded payload to inspection and work, plus one
operation step to work. The first bad sample determines the error.
A validation failure writes nothing and leaves accepted frames intact.
Check fit again before retrying. Each retry needs its own full budget.
Skip empty blocks. Zero frames with no samples return a shape error.
While the writer is open, every refused call carrying audio holds
the first error, whether submitted by `append` or `retry_append`.
Empty calls never create or clear a hold. Only a successful nonempty
retry at the accepted offset clears it. After a split retry succeeds,
send the remainder through ordinary `append`.
While held, ordinary append and finish repeat the first error.
Use `accepted()` as the frame offset, regardless of channel count.
It advances only by a complete submission. To salvage only the accepted audio, call
`finish_prefix` and inspect `prefix.size.frames`. See [recovery](docs/adr/0006-recovery.md).
A sink failure closes the writer. See [writer accounting](docs/adr/0003-block-accounting.md).

Stage output privately. Resolve every intended submission, compare
the reported frames or samples per channel with the independently
planned length, and require successful completion and close before
renaming. Never publish a salvaged prefix as the complete export.
Check `finish` for `Ok(size)` and compare `size.frames`. Discard
failed output even if it opens. A sink can store bytes before reporting
an error. An inspector cannot tell whether the writer finished.

## Inspect a file

Run the [inspection example](examples/inspect_aiff.rs) from the package
directory with a path to your own file.

~~~sh
cargo run --example inspect_aiff -- path/to/input.aiff
~~~

The example checks the layout and reads the first frame in strict mode.
It sets its own limits, including eight channels and a 1 GiB extent.
Inspection alone cannot certify sample contents. A successful finish
does not guarantee durable storage. Keep file I/O off the audio callback.

Size the caller-owned destination for `frames × channels` samples using
checked arithmetic. On Windows x64 with Rust 1.99.1 each `Sample` occupies
16 bytes, so 1,024 stereo frames need 32 KiB plus one encoded frame of
scratch space. Use `size_of::<Sample>()` for the target. Even if a read
window includes padding or another chunk, the reader stops at the
declared frame count and leaves unused destination slots untouched.

Keep one reader across partial frames and retries. Its limits apply to
the entire session, including seek distance in both directions. For a
long loop, end a batch on a complete frame. Carry the next frame index,
first warning and any stream-wide accounting into the next batch. Budget
for the initial seek when opening a fresh reader on the same layout.

A failed seek preserves the current position and any partial frame.
Continue at the previous required byte offset on the same immutable
source. A successful seek discards the partial frame.

## Check frame access and measure refills

First inspect the immutable input. Each feed handles one field group or
skip. Follow the requested offsets until the validated layout is ready.

~~~rust
use transit_audio_file_aiff::{Inspector, Layout, Limits, Revision, SizeMode, Window};

fn inspect(revision: Revision, file: &[u8], limits: Limits) -> Option<Layout> {
    let len = u64::try_from(file.len()).ok()?;
    let mut scan = Inspector::new(revision, SizeMode::Strict, limits, Some(len), None);
    while let Some(need) = scan.need() {
        let tail = file.get(usize::try_from(need.offset).ok()?..)?;
        let bytes = &tail[..tail.len().min(4096)];
        let window = Window { revision, at: need.offset, bytes };
        scan.feed(window, bytes.len() == tail.len()).ok()?;
    }
    scan.layout().cloned()
}
~~~

The read loop uses that layout and the same stable byte slice. Supply
whole frames of destination space. `produced_frames` counts frames **for this call**.
An interleaved stereo frame takes two sample slots. `Signed` holds a
right-justified code. Divide by 2 raised to (precision − 1) for unit scale.
Float variants hold IEEE bits. Use `from_bits` without integer scaling.

~~~rust
use transit_audio_file_aiff::{Revision, Window, Layout, Limits, Padding, Reader, Sample};

fn excerpt(revision: Revision, file: &[u8], layout: &Layout, limits: Limits, first: u32,
           out: &mut [Sample]) -> Result<(), &'static str> {
    let channels = usize::from(layout.channels);
    if channels == 0 || !out.len().is_multiple_of(channels) {
        return Err("need whole frames");
    }
    let mut scratch = vec![0; layout.stride as usize];
    let mut reader = Reader::new(layout, revision, Padding::Reject, limits, &mut scratch)
        .map_err(|_| "open")?;
    reader.seek(revision, first).map_err(|_| "seek")?;
    let mut written = 0;
    while written < out.len() {
        let need = reader.progress().need.ok_or("past end")?;
        let at = usize::try_from(need.offset).map_err(|_| "offset")?;
        let tail = file.get(at..).ok_or("short file")?;
        let block = &tail[..tail.len().min(4096)];
        let p = reader.read(Window { revision, at: need.offset, bytes: block }, block.len() == tail.len(),
                            &mut out[written..]).map_err(|_| "read")?;
        if p.consumed == 0 && p.produced_frames == 0 { return Err("no progress"); }
        written += p.produced_frames * channels;
    }
    Ok(())
}
~~~

Only set EOF at the physical end. Truncation can leave a valid prefix
in the destination and advance the reader. For temporary starvation wait
for more input at the requested offset. Never spin on an empty window.
For atomic delivery the adapter must stage the output and use a temporary
reader. Check the revision accompanying **each** block. On change discard
the reader and layout, assign a new revision and inspect the replacement.

Supply the same `Revision` at inspection, reader creation and seek.
Equal values must describe the same immutable source revision throughout
inspection and access. Pass `Window { revision, at, bytes }` to `feed`,
`read` and `read_with_report`. The token must come from the source of
the bytes, including cache hits. Copying the layout token onto new data
defeats the check. Reusing a token for changed bytes is undetectable.
A mismatch returns `Error::Stale` (inside `ReadError::Input` when reading)
before any charges, report reset, cursor movement or sample writes.
See the [revision migration](docs/adr/0007-revision.md).

The [editor tests](tests/editor.rs) compare seeks with sequential decoding.
For each complete window tested, one read costs one request and one work
unit plus the bytes inspected. A seek costs one more work unit. Its travel
counts separately as skipped bytes. Seeking past the end costs one work
unit and leaves the frame position unchanged.

Run the separate 8-bit sweep over all channel counts with
`cargo test --release -p transit-audio-file-aiff --test editor -- --ignored`.

The [playback example](examples/playback.rs) checks exact sample words and
positions before timing reads from memory. Run in release mode. The final
argument sets the number of timed passes per case.

~~~sh
cargo run --locked --release --example playback -- 7
~~~

CSV output gives elapsed nanoseconds for a whole pass. Divide by the
read count for mean time per request. Compare equal-sized sequential
and seek workloads on the same host. Disk access and conversion to planar
audio are outside the measurement.

To measure a contiguous 65,536-frame refill and conversion to planar
binary32, run the optional cost comparison.

~~~sh
cargo run --locked --release --example playback -- 3 costs
~~~

Each timed pass covers eight blocks. Divide elapsed nanoseconds by
`blocks` for the mean per refill. Compare `reader` and `reader_and_planar`
directly across builds. The conversion-only case reads eight saved
blocks while the combined case reuses one buffer. Their timings are
not additive. The direct reference omits validation and accounting.
