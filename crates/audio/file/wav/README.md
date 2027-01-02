# transit-audio-file-wav

**Under qualification.** Inspect RIFF/WAVE, RF64 and BW64 without
loading the recording. Select complete encoded frames by their original
frame positions. The library uses caller storage, safe Rust and no
dependencies. The plain writer exports RIFF/WAVE and RF64 to a
caller-owned sink. For process-failure recovery, use the separate
`writer::recovery::Recording` constructor. Installation stays with the caller.
A clean inspection establishes structural
eligibility for reading. It cannot establish that a recording finished.

## Start an inspection

With an unknown length, the inspector asks for evidence. Supply the
requested range or confirm contiguous coverage when the source can
guarantee it. Keep the same revision for the same immutable source.

~~~rust
use transit_audio_file_wav::{
    Descriptor, Entry, Finding, Inspector, Limits, Revision,
};

let mut descriptors = [Descriptor::EMPTY; 8];
let mut entries = [Entry::EMPTY; 4];
let mut findings = [Finding::EMPTY; 8];

let inspector = Inspector::new(
    Revision(1),
    0,
    None,
    Limits::UNLIMITED,
    &mut descriptors,
    &mut entries,
    &mut findings,
)
.expect("valid inspection configuration");

println!("Next evidence request: {:?}", inspector.report().status);
~~~

This example only asks for the first request. For untrusted inputs set
finite resource limits. The [command-line example](examples/inspect_wav.rs)
uses bounded storage and explicit limits. It assumes a stable file and
uses its length to skip audio while inspecting the structure.

~~~sh
cargo run --locked -p transit-audio-file-wav --example inspect_wav -- recording.wav
~~~

## Read an excerpt

This example uses an immutable slice and returns encoded bytes in file
order. For a changing source pass the revision that came with each block.
An adapter requiring atomic delivery must stage output and cursor state.
Discard both on failure. Inspect again after a revision change.

~~~rust
use transit_audio_file_wav::*;

fn excerpt(file: &[u8], rev: Revision, limits: Limits, first: u64,
           count: u64, out: &mut [u8]) -> Option<()> {
    let mut records = [Descriptor::EMPTY; 64];
    let mut entries = [Entry::EMPTY; 16];
    let mut findings = [Finding::EMPTY; 16];
    let eof = u64::try_from(file.len()).ok()?;
    let mut scan = Inspector::new(rev, 0, Some(eof), limits, &mut records,
                                  &mut entries, &mut findings).ok()?;
    loop {
        match scan.report().status {
            Status::Need(Need::Bytes(s)) => {
                let bytes = file.get(usize::try_from(s.start).ok()?..usize::try_from(s.end).ok()?)?;
                scan.submit(Window { revision: rev, at: s.start, bytes }).ok()?;
            }
            Status::Need(Need::Presence(s)) if s.end <= eof => {
                scan.confirm(rev, s).ok()?;
            }
            Status::Need(Need::End(_)) => { scan.declare_end(rev, eof).ok()?; }
            Status::Complete if scan.report().clean() => break,
            _ => return None,
        }
    }
    let data = scan.descriptors().iter().find(|d| d.id == *b"data")?;
    let selection = scan.select(rev, data.occurrence, data.payload?).ok()?;
    let end = first.checked_add(count)?;
    let stride = usize::from(selection.layout().stride);
    if end > selection.end() || out.len() != usize::try_from(count).ok()?.checked_mul(stride)? {
        return None;
    }
    let mut scratch = vec![0; stride];
    let mut cursor = selection.cursor(rev, &mut scratch, limits).ok()?;
    cursor.seek(rev, first).ok()?;
    let mut written = 0;
    while cursor.position().frame < end {
        let p = cursor.position();
        let tail = file.get(usize::try_from(p.required).ok()?..)?;
        let bytes = &tail[..tail.len().min(4096)];
        let remaining = end - p.frame;
        let reply = cursor.read(Window { revision: rev, at: p.required, bytes },
            Request { start: p.frame, count: remaining, capacity: remaining,
                      confirmed_end: Some(eof) }).ok()?;
        if reply.consumed == 0 && reply.delivered == 0 { return None; }
        for part in [reply.staged, reply.direct] {
            out[written..written + part.len()].copy_from_slice(part);
            written += part.len();
        }
    }
    (written == out.len()).then_some(())
}
~~~

An empty temporary window can return `Need` indefinitely. Wait for new
bytes or stop. A confirmed physical end permits a `ShortStorage` error.
`delivered` counts complete frames for this call, including a completed
staged frame. An overlapping prefix does not count toward `consumed`. Resume at
`position().required`. PCM uses little-endian storage. Remove low padding
and center unsigned 8-bit PCM at its midpoint. Wider PCM is signed.
Divide the resulting code by 2 raised to (valid bits − 1) for unit scale.
Interpret IEEE words as floats without integer scaling.

Require a clean report. Select an aligned byte range within the proved
audio. Give each cursor its own scratch for one split frame. Consume a
completed staged frame before the directly borrowed bytes. Release both
borrows before advancing the cursor. When a call returns a staged
frame, the same scratch cannot hold a second partial frame. Resubmit
any unconsumed suffix at the next required offset. An empty range at the end is valid.

A failed seek preserves the current position and any partial frame.
Continue at the previous required byte offset on the same immutable
source. A successful seek discards the partial frame. If the bytes have
changed, assign a new revision and inspect again.

For an all-or-nothing editor fetch, verify the revision and stage the
entire requested byte range before moving the cursor. A short window is
valid input and can advance it. In the [editor tests](tests/editor.rs),
each consumed byte, submitted window and successful seek costs one work
unit each. Seeking past the end costs zero. `Dimension::Offered` records
the largest individual window. Sum consumed lengths for total byte traffic.
The RF64 test crosses the 4 GiB offset without allocating the recording.

Run the separate 8-bit sweep over all channel counts with
`cargo test --release -p transit-audio-file-wav --test editor -- --ignored`.

See [scope and provenance](docs/adr/0001-contract.md) for supported
representations, limits and the distinction between findings and fields.

## Export a block

Pass one through eight planes in file order. Use signed 16-bit input
for PCM16, signed 32-bit input for PCM24 or PCM32, and f32 for float.
PCM24 takes unshifted codes. Float preserves all bits including NaNs.
Choose a mask only when the plane order matches the speaker positions.
The writer does not route channels, sanitize, quantize or dither.

~~~rust
use transit_audio_file_wav::writer::{Encoding, Format, Limits, Planes, Sink, Writer};

struct Buffer([u8; 88]);
impl Sink for Buffer {
    type Failure = ();
    fn write_at(&mut self, at: u64, bytes: &[u8]) -> Result<usize, ()> {
        let start = usize::try_from(at).map_err(|_| ())?;
        let target = self.0.get_mut(start..).and_then(|s| s.get_mut(..bytes.len())).ok_or(())?;
        target.copy_from_slice(bytes);
        Ok(bytes.len())
    }
}

let format = Format { rate: 48_000, channels: 2, encoding: Encoding::Pcm16, mask: None };
let limits = Limits { frames: 2, block_frames: 2, extent: 88, samples: 4,
                      requests: 4, bytes: 100, work: 108 };
let mut writer = Writer::new(Buffer([0; 88]), format, Some(2), limits);
writer.begin().unwrap();
let channels: &[&[i16]] = &[&[10, 20], &[-10, -20]];
writer.append(Planes::I16(channels), &mut [0; 8]).unwrap();
let size = writer.finish().unwrap();
assert_eq!((size.frames, size.bytes), (2, 88));
assert_eq!(&writer.into_inner().0[..4], b"RIFF");
~~~

Use `None` for an unknown frame count. Provide a fresh seekable
destination and scratch for one entire interleaved submission.
The initial header describes zero frames. Finish may change it to
RF64 without moving audio. Enforce the reported final byte length.
An incomplete declared export can accept more frames.

Set `frames` for the whole export and `block_frames` for the largest
submission. Calculate in widened integers. Budget `extent` for the header
(at most 116 bytes), interleaved payload and possible odd-byte pad.
Budget `samples` for frames times channels plus any samples examined on
rejected attempts. Reserve one request for the header, one per nonempty
payload transfer and up to five for finishing. In `bytes` count the
header and payload, possible pad and all patch transfers even when
they overwrite existing bytes. Allow 12 patch bytes plus 36 for RF64
and four for float. Set `work` to the sum of samples, requests and
bytes. Leave room to finish the current prefix as well as the next.

In the example the 80-byte header and eight payload bytes occupy 88
bytes. The two patches add 12 charged bytes. Four samples, four requests
and 100 transferred bytes cost 108 work units.

While the writer is open, every refused call carrying audio holds
the first error, whether submitted by `append` or `retry_append`.
Empty calls never create or clear a hold. Only a successful nonempty
retry at the accepted offset clears it. After a split retry succeeds,
send the remainder through ordinary `append`.
Use `accepted()` as the frame offset. Only a full successful submission
advances it. Use `finish_prefix` to salvage the accepted frames and
inspect `prefix.size.frames`. A failed transfer forbids both finishes.

Stage output privately. Resolve every intended submission, compare
the reported frames or samples per channel with the independently
planned length, and require successful completion and close before
renaming. Never publish a salvaged prefix as the complete export.

See the [writer decision](../../../../docs/adr/0035-wave-output.md)
and [qualification evidence](docs/output.md).

## Record with process-failure recovery

Use this mode for a new, unknown-length recording on qualified storage.
The application must exclusively own the files. Preserve the binding,
original zero-frame header, its independently verified SHA-256 and the
creation record separately from the audio and two progress slots. The
[runnable memory example](tests/recovery.rs) uses synthetic evidence.

~~~sh
cargo test -p transit-audio-file-wav --test recovery example_record_acknowledge_and_reconstruct
~~~

Choose a maximum append in frames. Keep the pending block unchanged until
its delivery is acknowledged. After each nonempty successful append,
deliver the new cumulative frame count and call `acknowledge` with that
count. A refused block follows the plain writer's explicit retry rules.
After a transfer error stop immediately. Even a failed marker write can
have committed the entire block. Replaying it could duplicate audio.

If the application fails while the system keeps running and completed
writes remain visible, recovery includes every acknowledged frame. A
single pending block is included only if published. After power loss or
a system crash there is no such guarantee. Without continuity evidence
the reconstructed audio is unverified. Preserve both originals and the
unproved suffix for explicit salvage. Never install that result automatically.

Run `recover` on stable originals with a separate destination. Check
`certified`, the acknowledgment and pending evidence, and `exposure`.
A verified copy can still be missing an unpublished append. When the
receipt log is ahead of the surviving audio, show the reported loss of
acknowledged frames. A damaged published body or a short file can also
yield a shorter, unverified copy. Inspect `salvage` for the discrepancy.
Do not discard history to obtain a copy. Explicitly
confirm installation and retirement before cleanup. See the
[adapter requirements](../../../../docs/adr/0036-wave-binding.md) and
[costs and qualification](docs/recovery.md).
