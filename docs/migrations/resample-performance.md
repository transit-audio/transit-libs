# Fractional reader performance · 2026-12-15

Compared with the extracted reader at `047c2ed`, the
[fixed strides and stereo accumulators](../../crates/audio/resample/docs/adr/0002-strides.md)
reduced median time in all four paired runs at each of nine rates.
The largest improvement was at 32×. The 16.47× case remains over budget.

## Stereo timings

Each entry shows **baseline / optimized** median nanoseconds per output
frame. The same Ryzen 9 5900X ran Windows build 26300 and Ubuntu under
WSL. Both used Rust 1.99.1 release defaults, no custom CPU flags, and the
same portable math dependency. The two hosts share hardware.

| Source frames per output frame | Windows 1 | Windows 2 | Linux 1 | Linux 2 |
| ---: | ---: | ---: | ---: | ---: |
| 0.5 | 109 / 95 | 125.5 / 114 | 97.5 / 88.5 | 116 / 99.5 |
| 48000 / 44100 | 241 / 169 | 271 / 164 | 198.5 / 127.5 | 243.5 / 184.5 |
| 1.0594630943592953 | 274.5 / 219 | 284 / 181 | 202 / 128 | 252 / 165.5 |
| 2 | 441 / 170 | 483.5 / 168.5 | 366.5 / 148.5 | 488 / 171.5 |
| 4 | 774.5 / 282.5 | 954 / 302.5 | 757 / 255.5 | 747.5 / 288 |
| 8 | 1659.5 / 487 | 1662.5 / 477.5 | 1372 / 420.5 | 1423.5 / 437.5 |
| 16 | 3440 / 969.5 | 3521.5 / 890.5 | 2721 / 773.5 | 3211 / 847.5 |
| 16.47 | 3511 / 2035.5 | 3819.5 / 2476.5 | 3046 / 1779.5 | 3743.5 / 2248.5 |
| 32 | 6305.5 / 1377.5 | 7280 / 1747.5 | 6088.5 / 1274 | 6979 / 1622.5 |

The temporary comparison harness linked both readers under distinct names.
Use the [benchmark](../../crates/audio/resample/examples/reader_bench.rs)
noise sequence, interleaved stereo source, 48,000 reads per trial and
positions `1024.25 + n * q`. Prepare each table before timing. For each
rate repeat baseline, optimized, optimized, baseline five times. Divide
elapsed nanoseconds by 48,000 using integer division before taking the
median of ten trials per implementation. Run sequentially after tests.

The standalone Windows benchmark gave 1,575.7 ns at 32×, or 7.56% of
one core at 48 kHz. At 16.47× it took 2,290.6 ns, or 11.00% against an
8.24% target for the whole clip. These timings exclude gain, fades and
mixing. Verify the complete path on reference hardware before adoption.
At 16.47× the reader still divides each tap distance by the rate.
An exploratory two-tap loop reduced its Windows median by about 4% in
one trial series. The extra traversal code was left out.

## Numerical checks

The [original comparison](resample.md) was extended to 20 rates by adding
8, 16, 48000/44100, both neighbors of 2 and the predecessor of 32.
The same 16,392 positions produced 327,840 cases. Compare each mono read
and both channels of an interleaved stereo read using the same deterministic
sequence extended to 4,096 values. Windows debug and release matched all
sample bits, tap ranges, direct indices and 16,386 table words. The five
lines of the release convergence report matched at printed precision.

Repeated the [workspace checks](../../AGENTS.md) on Windows, including
strict rustdoc and `python tools/consumers.py`. The Linux run repeated
format, all-target check, Clippy, rustdoc and both workspace test profiles.
Each platform passed 67 tests per profile. The gain exhaustive survey and
FFT pin printer stayed ignored. The individual reader release suite passed
18 tests on Windows with Rust 1.90 and 1.99.1. The 1.90 workspace also
passed the all-target check. ARM bare metal, macOS ARM64 and WebAssembly
were compile checks only for this change. No Transit build or publication.
