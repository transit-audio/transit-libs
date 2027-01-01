# transit-audio-file-flac

Inspect native FLAC metadata and decode one coded frame at a time into
signed integer planes. No heap, file handles or external dependencies.
This development reader does not yet seek, verify the audio digest or
write files. See the [reader contract](docs/adr/0001-contract.md).

## Read the first 42 bytes

The following synthetic header describes 48 kHz stereo. Zero in the
total field means the duration is unknown. This example checks only
the header and supplies no audio.

~~~rust
use transit_audio_file_flac::prefix42;

let mut header = [0u8; 42];
header[..8].copy_from_slice(b"fLaC\x80\0\0\x22");
header[8..12].copy_from_slice(&[0x10, 0, 0x10, 0]);
let fields = (48_000u64 << 44) | (1 << 41) | (23 << 36);
header[18..26].copy_from_slice(&fields.to_be_bytes());

let info = prefix42(&header).unwrap();
assert_eq!((info.rate(), info.channels(), info.bits()), (48_000, 2, 24));
assert_eq!(info.total(), None);
~~~

## Decode sequentially

For a caller-owned byte slice, supply a new window at each requested
offset. For file access, issue the same bounded reads on a worker.
Keep the same immutable source throughout. Choose limits independently
of declarations. This example permits at most 64 MiB of metadata and
16 MiB per frame. A file outside those example budgets may still be legal.

~~~rust
use transit_audio_file_flac::{Decoder, Fault, Inspect, Inspection, Limits};

fn visit(bytes: &[u8], scratch: &mut [i64], planes: &mut [&mut [i32]],
         mut consume: impl FnMut(&[&mut [i32]], usize)) -> Result<u64, Fault> {
    let limits = Limits {
        metadata_bytes: 64 << 20, metadata_blocks: 4096,
        frame_bytes: 16 << 20, work: 8 * (16 << 20),
    };
    let end = bytes.len() as u64;
    let mut scan = Inspection::new(end, limits);
    let mut window = bytes;
    let (info, audio) = loop {
        match scan.step(window)? {
            Inspect::Read { offset, len } => {
                let start = offset as usize;
                window = &bytes[start..start + len];
            }
            Inspect::Done { info, audio } => break (info, audio),
        }
    };
    let mut reader = Decoder::new(info, audio, end, limits);
    while reader.offset() < end {
        let frame = reader.decode(&bytes[reader.offset() as usize..], scratch, planes)?;
        consume(&planes[..usize::from(info.channels())], frame.samples);
    }
    reader.finish()?;
    Ok(reader.samples())
}
assert_eq!(visit(&[], &mut [], &mut [], |_, _| {}).unwrap_err().rule, "X.Truncated");
~~~

Use one output plane of at least the maximum block length per channel
and one i64 scratch cell per channel per sample in that block. Only
the first returned sample count in each plane is current. A 4,096-sample
stereo block needs 65,536 bytes of scratch and 32,768 bytes of output.
Both are reusable. The work limit counts input bit advances per attempt.
It does not bound elapsed time. A constant subframe can expand into
65,535 samples from very few bytes.

Inspection reads block headers. Call `validate_metadata` on the complete
metadata prefix for tag, padding and picture checks. Seek targets remain
unchecked. On `NeedMore`, supply a larger span from the same offset and
account for the repeated work. A refusal leaves outputs and committed
position unchanged. A late error cannot withdraw earlier calls. To
publish an entire import atomically, retain output until its required
checks pass. No reader operation establishes that an interrupted writer
finished.

Licensed under MIT OR Apache-2.0. See [NOTICE](NOTICE).
