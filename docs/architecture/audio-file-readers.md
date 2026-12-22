# Review of audio file readers for disk-backed playback

This review leaves the [AIFF contract](../../crates/audio/file-aiff/docs/adr/0001-contract.md)
unchanged. The format layer can answer which bytes a caller needs and
which frames they contain. The application owns file handles, scheduling,
workers, caches, prefetch, cancellation and playback deadlines. No file
operation belongs on a realtime thread.

## AIFF and AIFF-C

| Playback need | Evidence and limits |
| --- | --- |
| Inspect before decoding | With known length and range access, [inspection](../../crates/audio/file-aiff/src/inspect.rs) walks chunk headers and skips audio. It may need a header near the end. Optional identifiers and counts do not provide sampler loop points or instrument settings. |
| Incremental output | The [reader](../../crates/audio/file-aiff/src/read.rs) takes caller input, one frame of scratch and a whole-frame destination. It reports consumption and completion separately. The next request gives what is missing for a frame. A larger bounded window can supply many frames. |
| Frame addressing | For frame i, use the validated audio start plus i times the frame stride. The start excludes the SSND header and offset region. The frame index counts all channels together. |
| Partial reads and seeks | Seeking discards partial input. Seeking to the frame count denotes the end. Random access requires stable addressable bytes. A forward-only source may need replay after inspection. |
| Size arithmetic | Frame count is unsigned 32-bit. Length ceilings are 2,147,483,647 or 4,294,967,295 bytes per chunk. The FORM length excludes its first eight bytes. Absolute endpoints need wider arithmetic. Caller limits may be lower. |

A reader seek charges the absolute byte distance from the next unread
byte, including when the caller rewinds a partial frame. A round trip can
exceed the entire file size. Set the cumulative allowance accordingly.
A failed seek reports zero consumption and production for that call and
retains the buffered prefix.

The [acceptance suite](../../crates/audio/file-aiff/tests/pins.rs) checks
inspection without reading sparse payloads, source and destination splits,
frame seeks against sequential results, replay and shortened sources.
The largest synthetic FORM ends at byte offset 4,294,967,302 exclusive.
Sparse layout checks alone do not establish performance on real storage.
Use repeated short seeks, wide-channel refills, end-of-file windows and
long-running cumulative budgets when measuring a consumer. Include the
cost of converting interleaved words to the caller's sample layout.

### Resident input measurements

The [playback example](../../crates/audio/file-aiff/examples/playback.rs)
uses a repeating 257-frame signal. It inspects only the header of a
virtual file, one byte per request. Before timing, it checks positions,
consumption and every output sample, including raw floating-point words.
Refills overlap by four frames and include a backward jump, two reads
beyond 2 GiB and a return to the start. The sequential control reads
the same number of frames. Overview uses 240 forward seeks. Audition
uses 16 consecutive reads.

The table shows milliseconds per request for stereo. Each observation
is the elapsed time of a complete pass divided by its request count.
MAD is the median absolute deviation of those observations.

| Format | Workload | Frames | Minimum | Median | MAD |
| --- | --- | ---: | ---: | ---: | ---: |
| AIFF 24-bit | Seek and read | 65,536 | 0.9150 | 1.3503 | 0.0253 |
| AIFF 24-bit | Sequential | 65,536 | 0.9465 | 1.3621 | 0.0605 |
| AIFF 24-bit | Overview | 2,048 | 0.0238 | 0.0355 | 0.0045 |
| AIFF 24-bit | Audition | 4,096 | 0.0479 | 0.0885 | 0.0044 |
| AIFF-C fl32 | Seek and read | 65,536 | 0.8146 | 1.2885 | 0.0447 |
| AIFF-C fl32 | Sequential | 65,536 | 0.7484 | 1.2665 | 0.0755 |
| AIFF-C fl32 | Overview | 2,048 | 0.0240 | 0.0378 | 0.0013 |
| AIFF-C fl32 | Audition | 4,096 | 0.0470 | 0.0752 | 0.0076 |

Measured against 737bafc on a Ryzen 9 5900X running Windows 11 Pro
10.0.26300, Rust 1.99.1 x86_64 MSVC, default release flags and features.
Run the example with argument 1 in eight separate processes and discard
the first process. Total processor use averaged 73.0%, 64.8%, 77.6%, 73.6%,
76.1%, 84.4%, 88.6% in [pass order](aiff-playback.csv).
The CSV gives total nanoseconds per case in each process. Treat these as
loaded results. They cannot establish a seek penalty or a playback
deadline. CI checks correctness only.

The same checks cover 1, 16 and 64 channels. At 64 channels the
1,048,576-sample cap reduces each refill to 16,384 frames. On this
target a full destination takes 16 MiB at both 16 and 64 channels,
compared with 2 MiB for stereo. Reader scratch peaks at one packed
frame, at most 256 bytes here. These figures exclude the source window
and the caller's planar buffers. Callers can use smaller output windows
to reduce retained memory across tracks. The example reports logical
buffer lengths, not process memory or allocator counts.

## Questions for future reader reviews

- For WAV, which size variants are admitted, how are data ranges and
  padding validated, and when does frame stride permit direct addressing?
- For FLAC, can the caller locate a decodable starting point with or
  without a seek table? Bound the search, temporary storage and decoding
  needed to reach the requested sample. Specify what happens when those
  limits are exhausted. Distinguish a partial read from whole-stream
  integrity verification.
- For both, test metadata inspection without decoding the audio, split
  input and bounded caller storage, exact seek results against sequential
  output, and offsets near every supported limit. State which metadata
  fields are available and whether a source must be seekable.

These are review questions for future readers. They add no reader scope
to a writer contract.
