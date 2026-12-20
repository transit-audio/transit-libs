# Packed PCM · Windows callback measurements

[Transit #859](https://github.com/transit-audio/transit/issues/859)
reported a render regression at 512 frames. The [package change](../../crates/audio/pcm/docs/adr/0002-packed-conversion.md)
improves **capture**. The **render** improvement requires an adapter edit.
Keep the encoder, including truncation, NaN handling and saturation.

## Render

The trial adapters copy a three-byte array into a slice whose length comes
from the selected device format. On Rust 1.99.1 the compiled loop used a
temporary and a runtime-sized copy. Clamping after integer conversion in
the package still took about 4.7 µs for WASAPI and 4.9 µs for ASIO.
Instead, expose the width when writing each packed sample.

```rust
if let Some(dst) = slot.first_chunk_mut::<3>() {
    *dst = encode_i24_le(sample);
}
```

Here the caller iterates over exact sample slots. A missing slot is
unreachable for valid adapter buffers. Validate lengths before processing.
The optimized branch used direct byte stores. Do not use this path for
24 valid bits in a four-byte container.

## Capture

Decode three bytes as a signed, left-aligned integer with a zero low byte.
Reusing the full-width decoder avoids explicit sign extension. Every
packed code remains exactly representable. No extra byte is read.

## Results

Windows x86-64 MSVC, Ryzen 5 5600X, Rust 1.99.1, default package features,
opt-level 3, thin LTO, 16 codegen units, baseline SSE2. Processor load
sampled at start and end was 6% and 7%. Times are minimum / median / median
absolute deviation in ns per stereo callback. Compare each row within the
same executable. Layout and compiler version can materially affect costs.

| Direction | Frames | Original adapter | Initial package trial | Revised trial |
| --- | ---: | ---: | ---: | ---: |
| WASAPI render | 512 | 2255 / 2258 / 3 | 4808 / 4850 / 14 | 932 / 934 / 1 |
| ASIO render | 512 | 2713 / 2733 / 14 | 4920 / 4928 / 4 | 1404 / 1412 / 7 |
| WASAPI capture | 512 | 512 / 515 / 2 | 899 / 904 / 1 | 455 / 458 / 1 |
| ASIO capture | 512 | 918 / 922 / 2 | 1254 / 1263 / 5 | 921 / 923 / 2 |
| WASAPI render | 64 | 290 / 401 / 1 | 594 / 601 / 3 | 128 / 128 / 0.1 |
| ASIO render | 64 | 470 / 472 / 1 | 626 / 626 / 0.3 | 198 / 201 / 1 |
| WASAPI capture | 64 | 71 / 71 / 0.3 | 123 / 123 / 0.3 | 63 / 64 / 0.3 |
| ASIO capture | 64 | 124 / 124 / 0.2 | 166 / 167 / 0.6 | 123 / 124 / 0.1 |

Rust 1.100.0 reproduced the improvement at 512 frames (5% / 7% load).
On Rust 1.90.0 (2% / 1%), the fixed destination made little difference.
Revised render was still slower than original on that compiler. WASAPI
went from 840 to 944 ns and ASIO from 1,211 to 1,405 ns. Check the
shipping compiler before accepting the change.

## SIMD experiment

Enabling AVX2 alone left the mixed-format loops scalar. In a separate
WASAPI experiment, select the packed format once outside the loop and
zip samples with `as_chunks::<3>()` for capture or `as_chunks_mut::<3>()`
for render. Rust 1.99.1 with AVX2 emitted packed operations. Single-stepping
the measured executable on Windows confirmed 256-bit `vcvtdq2ps` and
`vmulps` during capture and `vmulps` during render. Timing was separate.

At 512 frames, capture fell from 421 ns (417 / 421 / 1, load 9% / 1%)
to 247 ns (244 / 247 / 1, load 10% / 25%) across the two AVX2 builds.
Baseline SSE2 capture with the specialized loop took 478 ns
(475 / 478 / 2, load 14% / 5%). AVX2 render medians were 866 and
887 ns. Consider the contiguous capture loop in the consumer if the
shipping target benefits. No production ISA flags or dispatch changed.

## Reproduction and limits

- Isolate the two adapters' conversion modules from Transit revisions
  `2fbbe5d59e67546ea1079c5e15cfd46621be2137` (original) and
  `4e14740ae4eef071d394cb77e934fc2c8549fe06` (trial). Use matching trait
  signatures with in-memory planes and interleaved buffers. The initial
  library was `dfc622bb1757de0a027bcbe916688bd51b0ce452`. For the revised
  trial use the updated decoder and fixed destination above.
- Use one callback of scratch space. Fill render scratch from a prebuilt
  sequence of signed 32-bit words formed by multiplying the sample index
  by 0x9e3779b9 modulo 2³² and scaling by 2⁻³¹ in binary32. Read rendered
  buffers for capture. Pass trait objects and data through black_box.
  Rotate the three variants per batch, warm up once and measure 11 batches
  of 1,048,576 frames each. Also test silence and 1.25 times the signal.
- Run both adapters' equivalence tests from the original revision. Each
  reported zero differences across 83,935,256 packed checks, plus the
  separate float sweep. Compare complete stereo render buffers and final
  capture scratch for 1, 3, 31, 64, 127, 512 and 513 frames, using scratch
  capacities of 1, 7, 64 and one full block in frames. These checks passed
  with Rust 1.90.0, 1.99.1 and 1.100.0 and the 1.99.1 AVX2 build.
- The isolated harness excludes device drivers and engine processing.
  Recheck the pinned build in Transit, including callback cost, device
  playback and capture, before completing [adoption](../adr/0013-pinned-adoption.md).
