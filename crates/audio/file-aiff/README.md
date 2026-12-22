# transit-audio-file-aiff

Inspect file structure without decoding sound, read interleaved frames into
caller storage or export a new file to a seekable destination. The library
uses safe Rust with no allocator or dependencies.

**Under qualification.** Independent interoperability checks for `twos`,
`FL32` and `FL64` remain open. See the [contract](docs/adr/0001-contract.md)
for limits, source records and exclusions.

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
writer.append(2, 1, &frame, &mut [0; 6]).unwrap();
let size = writer.finish().unwrap();
assert_eq!(planned, size);
let buffer = writer.into_inner();
let file = &buffer.0[..size.bytes as usize];
println!("Encoded {} frame in {} bytes", size.frames, file.len());
~~~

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

## Check frame access and measure refills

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
