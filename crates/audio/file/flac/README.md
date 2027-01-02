# transit-audio-file-flac

Inspect native FLAC metadata and decode one coded frame at a time into
signed integer planes. Seek to individual samples or verify a complete
stream using caller-owned buffers and I/O. The reader uses the PCM
package for exact sample packing. See the [reader contract](docs/adr/0001-contract.md)
and [access guarantees](docs/adr/0002-access.md).

## Write a seekable stream

Use signed, right-justified integer planes in file order. Choose 16, 20,
24 or 32 bits. This example uses an empty memory sink and a small seek
table for one short recording. For a file, perform each positional write
in full before replying. Reply with `Some(false)` on failure and discard
the incomplete output.

~~~rust
use transit_audio_file_flac::{Effort, Format, Operation, Point, Writer,
    WriteLimits, WriteSpace, WriteStep, prefix42, requirements};

fn drive<T>(mut op: Operation<'_, '_, T>, sink: &mut Vec<u8>) -> T {
    let mut reply = None;
    loop {
        match op.step(reply).unwrap() {
            WriteStep::Write { offset, bytes } => {
                let start = usize::try_from(offset).unwrap();
                let end = start + bytes.len();
                assert!(start <= sink.len());
                if end > sink.len() { sink.resize(end, 0); }
                sink[start..end].copy_from_slice(bytes);
                reply = Some(true);
            }
            WriteStep::Done(result) => return result,
        }
    }
}

let format = Format { rate: 48_000, channels: 1, bits: 24,
    effort: Effort::Balanced, mask: None };
let limits = WriteLimits { samples: 4096, extent: 65_536, requests: 128,
    bytes: 131_072, work: 100_000_000, metadata: 4096 };
let need = requirements(format).unwrap();
let mut pending = vec![0; need.pending];
let mut encoded = vec![0; need.encoded];
let mut scratch = vec![0; need.scratch];
let mut points = [Point::default(); 8];
let mut writer = Writer::new(format, limits, WriteSpace {
    pending: &mut pending, encoded: &mut encoded,
    scratch: &mut scratch, points: &mut points,
}).unwrap();
let mut file = Vec::new();
drive(writer.open(None, &[("TITLE", "Example")]).unwrap(), &mut file);
// Reject an out-of-range code, then submit the corrected block.
assert!(writer.append(&[&[0, -1, 8_388_608]]).is_err());
assert!(writer.finish().is_err());
drive(writer.retry_append(0, &[&[0, -1, 8_388_607]]).unwrap(), &mut file);
let result = drive(writer.finish().unwrap(), &mut file);
assert_eq!(result.end, file.len() as u64);
assert_eq!(prefix42(&file).unwrap().total(), Some(3));
~~~

The writer accepts signed 16-, 20-, 24- and 32-bit samples. It uses
fixed blocks of 4,096 samples per channel, except for a shorter final
block. Fast encodes channels independently. Balanced also tries higher
fixed predictor orders, partitioning and stereo decorrelation. Neither
mode uses linear predictive coding (LPC), escape partitions or wasted-bit
detection. The files are valid and lossless but can be larger than those
from a general-purpose encoder.

Use `DEFAULT_POINTS` for a 4,096-slot table. When full, the retained grid
becomes coarser. An explicit mask describes the supplied channel order.
The writer never rearranges samples.

With no unresolved append, finishing empty returns `W.Empty`. You can
still append audio and try again. The header alone is an unfinished
prefix. The reader requires at least one audio frame, as specified in
[RFC 9639 section 9](https://www.rfc-editor.org/rfc/rfc9639.html#section-9).

A refused append charges inspection work. Only the configured number
of planes with zero samples in every plane counts as empty.
While the writer is open, every refused call carrying audio holds
the first error, whether submitted by `append` or `retry_append`.
Empty calls never create or clear a hold. Only a successful nonempty
retry at the accepted offset clears it. After a split retry succeeds,
send the remainder through ordinary `append`.
While held, ordinary append and finish repeat the first error.
Use `samples()` as the frame offset, regardless of channel count.
Only `Done` advances it, by the whole submission even across multiple
encoded blocks. A failed transfer may have written bytes to the sink.
To salvage only accepted audio, drive `finish_prefix` and inspect
`prefix.summary.samples`.
A failed or abandoned outstanding write poisons the writer. See [recovery](docs/adr/0004-recovery.md).

Stage output privately. Resolve every intended submission, compare
the reported frames or samples per channel with the independently
planned length, and require successful completion and close before
renaming. Never publish a salvaged prefix as the complete export.
Check `finish` for `WriteStep::Done(summary)` and compare `summary.samples`.
Discard failed output even if it
opens and verifies. Patching the table, byte bounds, digest and total
is not atomic. A prefix ending on a frame boundary can be a valid
shorter stream with unknown length. If the final total patch fails,
the complete audio can even match the stored digest. Verification
cannot tell whether the writer finished. See the
[writer contract](docs/adr/0003-writer.md).

### Writer diagnostics

| Rule | Meaning |
| --- | --- |
| `W.Range` | Unsupported format, too many seek slots, invalid tag name, plane shape or sample code. For unequal lengths and invalid codes, check `channel`. |
| `B.Storage` | A required buffer is short or there are no seek slots. |
| `U.Mask` | Invalid channel count for mask interpretation, invalid or conflicting masks, or a reserved mask key supplied as a tag. |
| `W.Fit` | A limit would be exceeded. Read `Writer::refusal()` before the next operation for the resource. Compare `declared` (limit) with `observed` (required). |
| `W.State` | Call out of sequence, invalid retry, operation already complete or acknowledgment before a write. |
| `W.Unfinished` | A nonempty append was returned but never completed. Retry at the same offset or salvage the accepted prefix. |
| `W.Empty` | No audio to finalize. |
| `I.Write` | Missing or negative acknowledgment at the requested offset, or reuse of a poisoned writer. Discard the incomplete output. |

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

## Diagnose a refusal

Bytes are zero-based from the supplied native extent's start. Bit zero is
the most significant bit. Positions below refer to the start of a field
unless specified. A failed decode leaves the decoder and output unchanged.
Its offset, frame count and sample count identify the refused frame's
start, the preceding whole frames and the first sample of this frame.
Scratch contents are unspecified.

Optional fields are empty unless noted. Inside a subframe, including
resource and input faults, `channel` gives the zero-based **coded** channel.
For a property mismatch, `declared` gives the STREAMINFO value and
`observed` the frame value. A recognized tag reports its byte length in
`declared`. Fault names are compared exactly.

| Rule | Meaning and position |
| --- | --- |
| `NeedMore` | First unavailable byte of the supplied window. Retry from the same frame start with more bytes. |
| `X.Truncated` | End of the physical extent or supplied prefix before a required field completes. |
| `B.Budget` | Metadata header (byte 4 for the first), frame byte or bit at the limit. |
| `B.Storage` | Insufficient scratch or output, immediately after the frame header. |
| `N.Container`, `N.Foreign`, `N.Magic` | Ogg, bare frame sync or other non-native signature at byte 0. |
| `N.LeadingTag`, `N.TrailingTag` | Recognized ID3 at byte 0 or final 128-byte TAG at a frame boundary. |
| `M.First`, `M.Type127` | STREAMINFO missing first or forbidden type 127, metadata header bit 1. |
| `M.InfoLength` | STREAMINFO length differs from 34 at byte 5. |
| `M.BlockRange`, `M.FrameRange` | Minimum block too small at byte 8, inverted block bounds at 10 or inverted frame bounds at 15. |
| `M.Depth` | Unsupported depth at byte 20 bit 7. |
| `M.DuplicateInfo`, `M.DuplicateTags`, `T.DuplicateTable` | Repeated STREAMINFO, comment or seek table, duplicate header bit 1. |
| `M.Application` | Payload shorter than its identifier, length field. |
| `M.Extent` | Unrepresentable length or extent, length field or payload base. |
| `M.Padding` | First nonzero padding bit. |
| `M.Tags` | Invalid string or key at the invalid UTF-8 sequence or key byte, missing equals at field start, incomplete field at its start or first surplus byte. |
| `M.Picture`, `M.Icon` | Incomplete picture field or first surplus byte, or repeated icon type at picture payload start. |
| `F.Sync` | First differing bit in the first frame sync. |
| `F.Trailing` | No sync at a subsequent boundary, or finish called with bytes left. Points at that boundary. Damaged sync may look like junk even with samples outstanding. |
| `F.Strategy` | Changed blocking strategy at frame byte 1 bit 7. |
| `F.Number`, `F.NumberCode` | Unexpected ordinal or position at frame byte 4, or invalid coded number at its lead or offending continuation. |
| `U.BlockCode`, `F.Block65536` | Reserved block code at code field or unrepresentable block length at explicit length. |
| `F.BlockMax`, `F.BlockMin`, `F.FixedSize` | Above maximum, below minimum before end or wrong fixed length. Block code or explicit length. Short nonfinal blocks set `observed` to the exclusive frame end. |
| `F.RateCode`, `U.NonAudio`, `U.Rate` | Invalid rate code, zero rate or changed rate at rate code or explicit value. Frame rate mismatches include both values. Zero in STREAMINFO points to byte 18. |
| `U.Assignment`, `F.Stereo`, `U.Channels` | Reserved assignment or conflicting stereo or independent channel count at assignment. Count mismatches include both values. |
| `U.DepthCode`, `U.Depth` | Reserved depth or depth mismatch at depth code. Mismatch includes both values. |
| `F.ReservedBit` | Set reserved header bit at that bit. |
| `F.HeaderCRC`, `F.FrameCRC` | Checksum mismatch at the stored checksum. |
| `F.SubZero`, `U.SubType`, `F.Order` | Set leading bit at subframe start, reserved type or excessive predictor order at type field. |
| `F.Wasted` | No useful bits left, at the flag or first excessive unary zero. |
| `F.Precision`, `F.Shift` | Reserved LPC precision or negative shift at the respective field. |
| `U.Residual`, `F.Partition` | Reserved residual method or invalid partition order at the respective field. |
| `F.Rice`, `F.ResidualRange` | Excess quotient at the first excessive zero or forbidden residual at remainder start. |
| `F.SampleRange`, `F.ChannelRange` | Reconstruction exceeds width, at the residual start or the second subframe's start after stereo reconstruction. The latter names no individual sample or channel. |
| `F.Pad` | First set alignment bit. |
| `F.FrameBytes` | Encoded length outside declared limits at frame start. |
| `F.Total` | Excess samples at frame start or unequal total at finish at byte 21 bit 4. |

### Recognize a tail after a short block

A CRC-checked short block with bytes following retains its block fault.
If `fault.short_frame_end()` returns an offset, check the remaining
length and inspect up to three bytes there. Exactly 128 remaining bytes
beginning with `TAG` indicate a possible trailing tag. Other data without
a sync can be junk. A following frame can instead indicate an invalid
short block. Never discard data automatically. Supply an explicitly
chosen native extent and repeat the checks. The retry requires a new
decoder and a second full pass from the first frame. Budget for both passes. A CRC alone cannot establish
a complete recording.

## Verify and seek on a worker

This self-contained mono example has 16 copies of the code −7.
It verifies the audio checksum and saves a frame index, then requests
three samples at position 11. For a file, first inspect and validate
metadata and pass any complete seek table to `verify`.
Combine the `Span` from `Inspection::table()` and its bytes in a `Table`.
Use a unique revision per immutable source. Changing the source invalidates
the inspection, points, cursor and every outstanding operation.
The reader cannot detect a reused revision number when the declared
facts match, so a changed frame with a repaired checksum can still be
delivered as anchored after verification.

~~~rust
use transit_audio_file_flac::*;

let mut file = [0u8; 54];
file[..8].copy_from_slice(b"fLaC\x80\0\0\x22");
file[8..12].copy_from_slice(&[0, 16, 0, 16]);
file[18..26].copy_from_slice(&((48_000u64 << 44) | (15 << 36) | 16).to_be_bytes());
file[26..42].copy_from_slice(&[36,218,12,130,24,67,1,103,155,182,130,121,146,103,58,45]);
file[42..].copy_from_slice(&[255,248,96,0,0,15,199,0,255,249,242,7]);

let limits = Limits { metadata_bytes: 64, metadata_blocks: 1, frame_bytes: 64, work: 512 };
validate_metadata(&file[..42], limits).unwrap();
let source = Source { info: prefix42(&file).unwrap(), audio: 42,
    extent: file.len() as u64, revision: 1, limits };
let budget = Budget { requests: 8, bytes: 512, work: 4096, candidates: 4 };
let mut points = [Point::default(); 1];
let mut scratch = [0; 16];
let mut decoded = [0; 16];
let mut packed = [0; 2];
let mem = Workspace { scratch: &mut scratch, decoded: &mut decoded, packed: &mut packed };
let mut check = verify(source, None, &mut points, 1, mem, budget).unwrap();
let mut response = None;
let report = loop {
    match check.step(1, response).unwrap() {
        Step::Read { offset, len } => response = Some(&file[offset as usize..][..len]),
        Step::Done(report) => break report,
    }
};
assert_eq!(report.digest, DigestStatus::Verified);

let mut suffix = [0; 16];
let mut cursor = Cursor::new(source, &mut suffix).unwrap();
let mut output = [0; 3];
{
    let mem = Workspace { scratch: &mut scratch, decoded: &mut decoded, packed: &mut [] };
    let mut planes = [&mut output[..]];
    let mut staging = [0; 3];
    // Choose the maximum distance you can afford to walk, in samples.
    let coverage = report.index.classify(16, budget);
    assert_eq!(coverage.class, Class::Dense);
    let mut op = cursor.read_anchored(Some(11), Some(report.index), &mut planes,
                             &mut staging, mem, budget).unwrap();
    let mut response = None;
    while let Step::Read { offset, len } = op.step(1, response).unwrap() {
        response = Some(&file[offset as usize..][..len]);
    }
}
assert_eq!(output, [-7; 3]);
assert_eq!(cursor.position(), 14);
~~~

Pass `None` as the next target to consume the retained suffix. A short
response or `None` after a read request signals failed I/O. Abandon by
dropping the operation. Refusal leaves output and cursor intact. Use
`count` when only the observed duration is required. It reconstructs
frames in scratch and skips the digest. A missing digest is reported
as absent. A successful digest check cannot authenticate the source.

A read returns the exact count or fails. At the end a zero-length
read succeeds. A request crossing the end returns `B.Unresolved` if
the operation reaches that check within budget. With an unknown total
the error does not report remaining samples. Count first or retry with
a smaller request and a fresh budget.

### Choose the evidence before reading

A crafted file can contain valid frames inside another frame's samples.
Local search and file table checks can return different samples from
sequential decoding, or land past a frame that sequential decoding
would reject. Only `Evidence::Anchored` guarantees agreement with
sequential decoding on the same immutable source.

Use `read_anchored` to require this guarantee before delivery. For a
seek, supply a nonempty prepared index from a complete verification.
For sequential playback start with a fresh cursor and pass `None` as
the target. Continuing a locally checked read cannot upgrade its
evidence, even if an index is supplied. Verification alone does not
change what an unrelated local search can establish.

### Estimate the cost of a file table

Use `load_table` for direct access without a verification pass. Its
offsets are relative to the first frame on disk and absolute in memory.
Loading checks the structure even for discarded points. Verification
checks every supplied real target. A broken table can be explicitly
omitted on retry. A locally checked seek cannot vouch for the rest of
the stream. A sparse table can require more
requests than a search without a table. After jumping to a later table
point, the reader walks the gap. When the initial walk has already
matched the governing point, an ordinary read can still use bounded
search. A lone point at sample zero therefore costs no extra reads.
Classify the retained points before choosing a route.
An unknown tail counts as sparse. Density alone does not guarantee that
the operation fits the budget. For example, a caller accepting local
evidence can choose search instead of walking a large gap.

~~~rust
use transit_audio_file_flac::{Budget, Class, Index};

fn choose(index: Index<'_>, budget: Budget, max_gap: u64) -> Option<Index<'_>> {
    (index.classify(max_gap, budget).class == Class::Dense).then_some(index)
}
~~~

Pass the result to `Cursor::read`. For anchored seeks, prepare a denser
index or allow more work instead of falling back to local search.

## Size the buffers

For C channels, maximum block B and request of R samples per channel,
reserve 4CB bytes for each idle cursor's suffix plus the cursor itself.
Each active read adds 12CB bytes for scratch and decoded samples, 4CR for
staging, 4CR for output and one encoded request buffer. Sequentially
serviced cursors can share the temporary buffers. Stereo B = 4,096
and R = 2,048 uses 32 KiB per suffix and 128 KiB per active read before
encoded bytes and fixed state. Verification needs 12CB bytes and, with
a digest, at least C × ceil(bits / 8) packing bytes. Budget point storage
separately using `size_of::<Point>()`. These counts exclude stack and
the caller's metadata, I/O and indexing buffers.

Suggested starting ceilings for one random read follow. These are
application choices. A valid file may exceed them. Increase the total
operation budgets for sequential counting or verification.

| Limit | Desktop | Small device |
| --- | ---: | ---: |
| Channels × maximum block | 8 × 65,535 | 2 × 4,096 |
| Metadata bytes / blocks | 64 MiB / 4,096 | 64 KiB / 64 |
| Frame bytes / bit work | 16 MiB / 134,217,728 | 32 KiB / 262,144 |
| Requests / total bytes | 512 / 128 MiB | 128 / 1 MiB |
| Operation work / candidates | 2,147,483,648 / 256 | 16,777,216 / 64 |

Check channel and block ceilings after inspection and before allocating
buffers. Read charges include failed requests. Frame bit advances, search
and table work do not measure elapsed time. Use `cost()` for actual
charges and measure I/O latency on your own storage.

## Plan repeated access

A loaded table can have long gaps. At 48 kHz with 4,096-sample blocks,
a table beginning at a stride of 12 blocks and doubling its stride to
stay within 4,096 points has these maximum spacings.

| Duration | Spacing in samples | Spacing in seconds | One point per block |
| --- | ---: | ---: | ---: |
| 1 minute | 49,152 | 1.024 | 704 points |
| 2 hours | 98,304 | 2.048 | 84,375 points |
| 24 hours | 1,572,864 | 32.768 | 1,012,500 points |

Walking from the last retained point may cost more than bounded search.
Use `classify` before choosing a route. Pass no index for bisection on
a large unindexed range. A supplied table can require reading the first
frame to establish the blocking strategy, decoding from the point, and
reading successor headers. Request counts include those reads. Prepared
indexes trade sequential validation and storage for direct access. Use
stride one when the caller can store every coded frame boundary.

For scale, on x86-64 Windows with Rust 1.99.1 a point occupies 24 bytes,
a cursor 272, a delivery 1,128, a count operation 480 and a verification
operation 680, excluding borrowed buffers. These sizes are build-specific.
The decoder uses fixed state, a maximum of 32 predictor coefficients
and no recursive traversal. Check the linked stack on constrained targets.

## Operation diagnostics

The frame diagnostics above also apply during traversal. These additional
rules have bit zero and no channel. For table entries, `byte` is the
absolute byte in the supplied stream and `declared` is the original
zero-based entry index, even after thinning. Include the payload span
from inspection. A mismatched length or out-of-region span gives
`M.Extent` at the supplied payload offset.

| Rule | Meaning and position |
| --- | --- |
| `T.Length` | Invalid table length, payload start. |
| `T.Order` | Out-of-order samples or real point after placeholder, entry start. |
| `T.Offset` | Invalid or non-increasing offset, entry start. |
| `T.Target` | Inconsistent extent, block or frame target, entry start. |
| `S.Unanchored` | Missing prepared points for a strict seek or local evidence on continuation. Byte zero. |
| `S.Changed`, `S.Closed` | Incompatible revision or input facts, or operation already terminated. Byte zero. |
| `I.Read` | Missing or short reply at requested offset, or unsolicited input at zero. |
| `B.Unresolved` | Cannot establish the requested range at the indicated search position or end. |
| `D.Mismatch` | Complete audio digest differs at declaration byte 26. No sample is digest-verified. |

Invalid source offsets can also give `M.Extent` at the supplied audio
offset. Operation storage failures report `B.Storage` at zero. An operation
budget refusal reports `B.Budget` at the attempted request or probe,
at the table start for initial table admission, or at a frame being
checked against the table.

On `B.Budget`, inspect `fault.counter` to distinguish metadata bytes,
metadata blocks, per-frame bytes or work, operation requests, bytes,
work, candidate count and addressable storage. Other faults carry no
counter. Read fields directly or use a pattern with `..` to allow
extension.

### Replay editor reads

Run the public adapter against 96 stereo blocks of 1,024 samples each.

~~~sh
cargo test --locked --release -p transit-audio-file-flac --test adapter -- --nocapture
~~~

Each read prints requests, bytes and work charged by the operation.
Requested windows can overlap. Their sum can exceed the file size.
An ordinary seek may walk from the origin or a sparse table point,
or use bisection. Reuse the cursor for continuations.

The strict rows exclude the cost of verifying the file and preparing
one index point per frame. For this writer's completed output, reserve
`total.div_ceil(4096)` points at stride one. For unknown totals or
variable blocks, count frames first or handle `B.Storage` and retry
within a memory budget. Require `DigestStatus::Verified` from verification
if the import needs a matching audio digest. Anchored reads can succeed
when the digest is absent.

The package uses synthetic examples. It includes no example bytes from
RFC 9639 or external conformance files. See the
[source record](docs/adr/0001-contract.md).

### Measure the read path

Run the stereo sample checks and in-memory timing on a release build.

~~~sh
cargo test --locked --release -p transit-audio-file-flac --test pins cost::refill_cost -- --ignored --exact --nocapture
~~~

The probe times 16 operations at each rate and depth, with eight cursors
for reads. The 4,096-sample indexed series combines eight locations with
eight forward continuations. The larger series reads 65,536 samples per
channel. Count and verification traverse the same verbatim stream.
Samples are checked outside the timed region. Report machine load and
compiler alongside the results. The nearest-rank 95th percentile of
16 measurements is the maximum. Disk and scheduling delays are outside
these measurements.

Licensed under MIT OR Apache-2.0. See the package NOTICE file.
