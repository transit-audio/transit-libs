# transit-audio-file-wav

**Under qualification.** Inspect RIFF/WAVE, RF64 and BW64 without
loading the recording. Select complete encoded frames by their original
frame positions. The library uses caller storage, safe Rust and no
dependencies. It does not open files, convert samples or repair input.
This package has no writer. A clean inspection establishes structural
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
