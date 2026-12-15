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

## Fractional-rate follow-up

The [batched reader](../../crates/audio/resample/docs/adr/0003-fractional-distances.md)
uses the same per-tap divisions in groups of eight on long kernels. The
baseline here is `6e908d5`, including the stereo and exact-stride changes
above. Each cell shows baseline / batched ns per stereo frame. These are
medians of three paired series per OS using the ten trials per reader,
machine, compiler and inputs described above.

| Rate | Windows | Linux under WSL |
| ---: | ---: | ---: |
| 0.5 | 94 / 87 | 80 / 82.5 |
| 48000 / 44100 | 139.5 / 130.5 | 128.5 / 117.5 |
| 1.0594630943592953 | 144 / 167.5 | 126.5 / 118.5 |
| 2 | 147.5 / 150 | 135 / 138.5 |
| 3.95 | 499 / 519 | 420 / 376.5 |
| 4 | 267.5 / 264.5 | 235.5 / 243.5 |
| 4.01 | 512 / 349 | 433.5 / 295 |
| 8.70748299319728 | 1221.5 / 1026 | 919 / 624.5 |
| 16.47 | 1957 / 1502 | 1664 / 1158.5 |
| 31.99 | 3865 / 2772 | 3509.5 / 2363.5 |
| 32 | 1358 / 1332.5 | 1206 / 1113 |

At 16.47× all six paired medians improved. The reader alone took 1,364–1,548 ns
on Windows and 1,145–1,254 ns on Linux. The standalone Windows benchmark
measured 1,295 ns, or 6.21% of one core. The budget of about 1,716 ns
also needs to cover gain, fades and mixing. No complete clip was timed.
The shorter and fixed-stride cases did not consistently improve.
In a follow-up with 40 trials per implementation, the Windows one-semitone
median was 156 / 155 ns. The slowdown in the shorter series did not repeat
there. Windows 48000 / 44100 and 2× took 165 / 176 and 162 / 172 ns.
Neither difference repeated on Linux. Treat small differences on this
shared host as uncertain.

The [bit comparison](resample.md) used the 20 rates above plus 3.95,
both neighbors of 4, 4.01, 8.70748299319728 and 31.99. All 426,192 cases
matched the captured reader in debug and release on Windows. Another
100,000 deterministic stereo cases with positions from −300 to 2300
and rates from 3.9 to 32 matched. The convergence report was unchanged
at printed precision. The permanent cutoff test compares literal tap
arithmetic across 126 through 144 taps, including every remainder.

After integrating the standalone allocation probe from `f39ff9f`, both
workspace profiles passed on Windows and Linux with Rust 1.99.1 and default
features. Each ran 67 harness tests plus the separate allocation and
source-order executable. The Rust 1.90 Windows reader release suite and
Windows unpacked archive and isolated consumer tests passed. The separate
probe checks a known allocation and free before enforcing zero allocations,
reallocations and frees during table preparation and reading.
