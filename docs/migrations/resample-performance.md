# Fractional reader performance · 2026-12-15

Compared with the extracted reader at `047c2ed`, the
[fixed strides and stereo accumulators](../../crates/audio/resample/docs/adr/0002-strides.md)
reduced median time in all four paired runs at each of nine rates.
The largest improvement was at 32×. The initial 16.47× case exceeded budget.
See the [stereo clip measurements](#stereo-clip-measurements) for the batched reader.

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

## Stereo clip measurements

Run the [paired benchmark](../../crates/audio/resample/examples/reader_bench.rs)
with the default features and release profile.

~~~sh
cargo run --release --locked -p transit-audio-resample --example reader_bench
~~~

Both paths read 48,000 stereo frames at the positions above. The reader
writes each frame to a buffer. The clip path adds the frame to an existing
stereo bus initialized to (0.125, −0.25), with linear gain 0.75 and 100 ms
linear fades at both ends. Before timing, check both channels bit for bit
against the buffered reads with an independently calculated envelope.
Exclude table setup, bus reset and validation. Alternate which path runs
first across five pairs. This models one in-memory clip. It excludes disk
access, scheduling, automation and the rest of the Transit engine.

Median of three series of five runs per path on the same host and toolchain
as above, using the reader at `6aef351`. All values are ns per output frame.
The 48 kHz budget is `max(1, q / 2)` percent of one core. Positive margin
in the benchmark means time remaining. Each column has its own median.
Timing noise can make the mixed path appear faster. Subtracting these
medians cannot reliably isolate the cost of the envelope and bus addition.

| Rate | Budget | Windows read | Windows clip | WSL read | WSL clip |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0.5 | 208.3 | 113.6 | 113.2 | 95.5 | 97.2 |
| 48000 / 44100 | 208.3 | 213.4 | 212.8 | 151.4 | 152.6 |
| 1.0594630943592953 | 208.3 | 223.1 | 219.7 | 138.9 | 162.2 |
| 2 | 208.3 | 182.7 | 185.1 | 144.8 | 150.2 |
| 3.95 | 411.5 | 611.9 | 558.1 | 488.6 | 465.9 |
| 4 | 416.7 | 299.3 | 295.4 | 257.4 | 262.5 |
| 4.01 | 417.7 | 491.7 | 509.9 | 465.4 | 442.1 |
| 8.70748299319728 | 907.0 | 1144.2 | 1197.0 | 834.0 | 814.5 |
| 16.47 | 1715.6 | 1783.0 | 1816.6 | 1522.4 | 1468.3 |
| 31.99 | 3332.3 | 3188.4 | 3129.2 | 2940.1 | 3030.9 |
| 32 | 3333.3 | 1129.1 | 1204.4 | 1365.2 | 1359.0 |

At 3.95× all six clip medians exceeded budget. At 4× all six fit.
At 4.01× five exceeded budget. The 3.95× kernel falls just below the
[128-tap cutoff](../../crates/audio/resample/docs/adr/0003-fractional-distances.md).
Test a lower cutoff against the current reader with paired runs. That
experiment alone cannot address 4.01× or 16.47×, which already batch
distances. At 16.47× the Windows clip took 1,798–1,868 ns and the WSL
clip took 1,442–1,765 ns. Keep timing out of CI assertions.

### Source indexing experiment

A temporary consumer compared the clip path above with a caller-defined
`Frames` implementation over the same memory. Use `data.as_chunks::<2>().0`
to borrow complete stereo frames. Return two channels. In an inline
`sample`, convert the frame with `usize::try_from`, then use `get` for the
frame and channel, falling back to zero. This lets the compiler see the
fixed channel count without changing sample order or coefficient math.

Warm up once, then alternate order over ten pairs per rate. Compare both
mixed channels by bits after each pair. All 11 rates matched across three
series per OS. Each entry below is the median of the three percentage
changes in clip time relative to `Interleaved` within each series. Negative
means faster. Workspace tests ran concurrently, so use these comparisons
to choose experiments and repeat under controlled load before adoption.

| Rate | Windows | WSL |
| ---: | ---: | ---: |
| 3.95 | −3.4% | −5.1% |
| 4.01 | −7.8% | −11.1% |
| 8.70748299319728 | −12.7% | −8.0% |
| 16.47 | −7.9% | −8.5% |
| 31.99 | −14.3% | −11.6% |

The fixed-width view improved every series at 4.01×, 8.7075×, 16.47× and
31.99×. At 3.95× one Windows series slowed by 4.6%. Investigate source
indexing and the distance cutoff separately. No production API changed.

### Benchmark verification

Ran the [workspace commands](../../AGENTS.md#local-verification),
`cargo test -p transit-audio-resample --locked` and `python tools/consumers.py`
with Rust 1.99.1 and default features on `x86_64-pc-windows-msvc` and
`x86_64-unknown-linux-gnu` under WSL. Both passed 67 workspace tests in
each profile plus the allocation probe, 18 separate reader tests and the
archive and consumer checks. WSL used `python3` with the Python 3.12
`tomllib` module on its import path after Python 3.10 lacked the module.
The exhaustive gain survey and FFT pin printer stayed ignored.
`thumbv7em-none-eabihf` was compile-only. No macOS benchmark was run.
