# 0006 One state machine for two research destinations

The [initial experiment](0005-planar-trial.md) duplicated window progress.
Retain that revision as the planar control and the original raw reader
as the compatibility control. This research branch tests a private
destination chosen at entry. Only the reader charges windows, keeps
partial frames, records padding findings and advances the cursor.

Apply the [prefix rule](0002-contiguous.md) to whole signed 16, 24 and
32-bit planar transfers in both byte orders. Keep the raw fast paths
and incremental padded validation. Probe charges before a bulk commit.
On refusal use the incremental path from the original state. A destination
cannot report short writes, fail or mutate reader state. Preserve the
signed scaling rule and external buffers. Do not expose a destination
trait or add a second application callback.

A runtime callback adds a dispatch point per frame. A staged block adds
temporary storage and memory traffic. Static specialization risks code
growth and changes to neighboring loops. Require the original raw tests,
independent planar expectations, rejection-prefix and large controls,
then compare both paths and duplicate controls on every supported host.
Reopen for any mismatch or reproducible regression. No migration,
release or production approval follows from this trial.

## Raw compatibility controls

Use a separate, clean checkout of e455d9b as BASELINE. From this package
run `python tests/raw_compare.py BASELINE` and repeat with `--release`.
The script compiles the same independent synthetic trace generator against
each dependency-free reader. It compares each record, reports the first
difference and rejects a shortened matrix. Run outside ordinary unit
tests because the trace writes substantial temporary output.

Windows x64 rustc 1.90.0, 1.99.1 and 1.101.0 matched all 189,108 records
in both unoptimized and optimized builds. Cases include signed widths
1 through 32, both byte orders, float words, strict and permissive padding,
fragment boundaries, failed reservations, retries, seeks and final scratch.
The isolated implementation and fixture authors used separate inputs.
The access logs and resulting source artifacts were checked before use.

For each checkout inspect `rustc -O --edition 2024 --crate-type lib
--crate-name transit_audio_file_aiff --target TARGET --emit asm src/lib.rs`.
Rust 1.99.1 generated an additional bounds failure site in the raw read
body on Windows and Linux x64 and Apple ARM64. On Windows x64 and Apple
ARM64 the incremental store adds the channel index to a frame base and
tests it against output length in the loop. The base is available before
that addition. A source-level multiply does not prove a multiply per
channel. The compiler also moved bulk code into the read body, so comparing
only the size of that symbol would misstate total growth. Linux and Apple
were cross-compiled only. Measure raw encodings against e455d9b and planar
against the separate trial and decode-then-convert control before any
production decision. This experiment remains signed-only for planar output.

## Extended differential and interface boundary

The extended matrix adds 17,280 records for mono and six channels,
including first-channel dirty padding in the fourth frame. It also asserts
the expected values and strict refusals independently. The expanded total
is 206,388. The additional oracle used the same isolated role and its own
previous tests. Its logged reads and writes were audited before integration.

The signed planar method exists solely in the experimental build. Remove
the experimental entry before shipping. Preserve the existing raw API.
Any production planar interface requires a separate decision after cost
and compatibility review. Float layouts remain outside this signed trial.
