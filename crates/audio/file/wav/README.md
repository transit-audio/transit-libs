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
