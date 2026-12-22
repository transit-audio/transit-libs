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

The [acceptance suite](../../crates/audio/file-aiff/tests/pins.rs) checks
inspection without reading sparse payloads, source and destination splits,
frame seeks against sequential results, replay and shortened sources.
The largest synthetic FORM ends at byte offset 4,294,967,302 exclusive.
Sparse layout checks alone do not establish performance on real storage.
Use repeated short seeks, wide-channel refills, end-of-file windows and
long-running cumulative budgets when measuring a consumer. Include the
cost of converting interleaved words to the caller's sample layout.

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
