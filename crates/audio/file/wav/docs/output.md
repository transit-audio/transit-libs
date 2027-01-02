# Plain WAVE output qualification

The [decision](../../../../../docs/adr/0035-wave-output.md) separates
ordinary export from process-failure recovery. This evidence covers
ordinary export only.

## Independent inputs

Two separate author sessions received the same requirements and Rust
declarations. Their approved packet had SHA-256
`49f2b05f5f58ec0401665e973a4a86e7ae70c9890d95885f7529bee2feb8a28b`.
One implemented the writer. The other independently constructed
synthetic planes, expected bytes, a transfer script and a state model.
The coordinator audited the session logs before using either output.
Each author read only its assigned packet and wrote its own result.
No network access, project source or reference implementation was used
by either author. Isolation was by instruction and audit.

Integration included formatting, strict reader replay of the matched
writes, and an opt-in large export using the independent header oracle.
No external files are required to run the repository tests.

## Reproduce

~~~sh
cargo test --locked -p transit-audio-file-wav --test output
cargo test --locked --release -p transit-audio-file-wav --test output -- --ignored
~~~

The default suite exercises ordinary and explicit prefix closes, exact
write order, short and failed transfers, budget edges and retries. It
compares known and unknown lengths with one through eight channels.
The reader checks sparse reference headers at the promotion and sample
count boundaries against a confirmed extent. The existing inspection
suite separately challenges malformed sizes and count declarations.
The opt-in test sends 4 GiB of eight-channel binary32 through the
writer using a 1 MiB buffer. Its sink retains only the header and checks
payload offsets. It checks the promoted RF64 header byte for byte.

## Local external checks

Windows x86-64, Rust 1.99.1 release. A separate consumer used the
workspace's existing stats_alloc 0.1.10 instrumentation with preallocated
buffers. Across four encodings, eight channel counts and absent or
explicit masks, open, short-scratch refusal, corrected retry and finish
made zero allocator calls in the 64 measured sequences.

The pinned official FLAC 1.5.0 Windows x64 executable had SHA-256
`ff23d9cbc11d18c02f262c3ee455830ea13fbe8d9876249f0bdf101e3ad66709`.
It was used locally as a black box. Encode the exported file, then
decode to signed little-endian raw PCM and compare with the input.
No executable, external source or reference output is distributed.

- All 48 integer RIFF files agreed exactly. Each used 99 frames at
  48 kHz. For zero-based frame i and channel c the code was
  `(5389*i + 827*c) mod 65536 - 32768`. The masks were absent or the
  lowest channel-count bits set. Full-width extremes are also covered
  by the independent byte tests.
- A separate RF64 export contained 536,870,912 stereo PCM32 frames
  at 48 kHz, maximum left and minimum right. All 4,294,967,296 decoded
  payload bytes matched. The output file occupied 4,294,967,400 bytes.
- Float words, including nonfinite payloads, use the independent byte
  oracle and structural reader. No external float decode is claimed.
