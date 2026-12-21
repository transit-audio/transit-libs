# Fractional reader performance · 2026-12-15

The [controlled rerun](#controlled-rerun) supersedes the earlier budget
conclusions. The 5900X measurements below remain historical comparisons.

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

## Stereo slices and short fractional reads

[Reader decision 0004](../../crates/audio/resample/docs/adr/0004-stereo-cutoff.md)
removes the 128-tap cutoff and adds a direct `Frames` implementation for
stereo slices. The [example](../../crates/audio/resample/examples/reader_bench.rs)
now measures pairs by default. Append `-- --interleaved` to the command
above for the runtime channel count.

A temporary consumer linked the baseline at `7042ccc` and the candidate.
Use the same host, compilers, release defaults and 48,000-frame clip as
above. Compare three paths in one process.

1. Baseline with `Interleaved` and the 128-tap cutoff.
2. Candidate with `Interleaved` and no cutoff.
3. Candidate with the same buffer borrowed as stereo pairs.

Warm each path once per rate. Run all six permutations of the three paths
and compare both mixed channels by bits after each round. Every frame
matched. Take the mean of the middle two times per path, then the median
of three such series. No workspace tests ran during these timings.
Each OS column gives **baseline / dynamic / pairs** in ns per output
frame. The budget applies to one clip at 48 kHz.

| Rate | Budget | Windows | Linux under WSL |
| ---: | ---: | ---: | ---: |
| 0.5 | 208.3 | 115.2 / 115.9 / 101.7 | 108.8 / 108.9 / 95.8 |
| 48000 / 44100 | 208.3 | 225.2 / 193.0 / 155.6 | 201.9 / 157.6 / 123.8 |
| 1.0594630943592953 | 208.3 | 209.3 / 170.8 / 132.3 | 183.2 / 138.7 / 114.3 |
| 1.95 | 208.3 | 339.0 / 273.0 / 218.1 | 314.5 / 260.2 / 210.8 |
| 2.0 | 208.3 | 173.7 / 169.0 / 162.1 | 173.4 / 167.5 / 156.4 |
| 2.01 | 209.4 | 306.2 / 239.6 / 204.3 | 298.0 / 260.7 / 197.7 |
| 2.5 | 260.4 | 388.9 / 281.2 / 264.3 | 392.0 / 276.3 / 235.8 |
| 2.99 | 311.5 | 493.9 / 378.1 / 324.8 | 477.5 / 363.4 / 302.1 |
| 3.01 | 313.5 | 480.8 / 375.4 / 330.1 | 491.3 / 358.9 / 298.1 |
| 3.5 | 364.6 | 546.9 / 407.5 / 332.6 | 561.7 / 397.6 / 316.9 |
| 3.95 | 411.5 | 602.6 / 495.7 / 386.7 | 625.3 / 425.8 / 357.7 |
| 4.0 | 416.7 | 320.0 / 310.7 / 287.9 | 295.2 / 292.1 / 268.0 |
| 4.01 | 417.7 | 504.5 / 498.2 / 416.6 | 411.4 / 436.9 / 353.9 |
| 8.70748299319728 | 907.0 | 1253.5 / 1226.4 / 980.8 | 904.2 / 870.8 / 754.0 |
| 16.47 | 1715.6 | 1864.2 / 1896.2 / 1622.2 | 1670.7 / 1626.3 / 1505.5 |
| 31.99 | 3332.3 | 3466.9 / 3574.4 / 2862.1 | 3069.6 / 3128.3 / 2626.4 |
| 32.0 | 3333.3 | 1860.9 / 1863.3 / 1510.6 | 1621.8 / 1739.1 / 1464.7 |

At 3.95× a preliminary 64-tap cutoff reduced the dynamic median from
634.4 to 474.5 ns on Windows and 656.1 to 445.1 ns on Linux. It left
1.95× scalar. In a separate comparison with the 64-tap build, batching
all complete groups reduced the dynamic 1.95× median from 343.7 to
285.1 ns on Windows and 320.4 to 224.6 ns on Linux.

With pairs, 16.47× fit in all six final series. At 3.95× one Windows
series reached 428.9 ns. The 1.95× median exceeded budget on both systems.
Windows also exceeded budget at 2.5×, 2.99×, 3.01× and 8.7075×.
Small margins on a shared host do not establish a deadline guarantee.
For dynamic input above four, the same tap loop runs in both versions.
Timings varied in either direction, including a 6.8% median increase
across the three Linux comparisons at 32×. Three further series with
the same Linux binary measured −3.2%, 0.0% and +3.8% there. The stereo
view was 12.8–18.7% faster than baseline in those three series.

### Stereo verification

Repeated the [workspace commands](../../AGENTS.md#local-verification)
and `python tools/consumers.py` in the same environments as the benchmark
verification above. Ran `cargo test -p transit-audio-resample --locked`
and the same command with `--release`. Both systems passed 68 workspace
tests and 19 package tests per profile, plus the standalone allocation
and source-order probe. The gain exhaustive survey and FFT pin printer
remained ignored. The Windows Rust 1.90.0 package release tests and
workspace all-target check also passed. Rust 1.99.1 compiled workspace
libraries for `thumbv7em-none-eabihf`, `aarch64-apple-darwin` and
`wasm32-unknown-unknown` without executing on those targets.

On Windows, repeated the [captured reader comparison](resample.md)
in debug and release with the same 426,192 cases and 16,386 table words
as the fractional follow-up. Also compared 100,000 deterministic stereo
positions from −300 to 2300 with rates sampled across [0, 32). Both
the dynamic and paired paths matched the captured sample bits.

## Controlled rerun

The Ryzen 9 5900X had no recorded total load in the original comparisons.
The independent review observed 90–95% CPU on that host later. That could
explain the misses, but different hosts and builds cannot establish cause.

On a Ryzen 5 5600X, run the Windows build 26300 MSVC and Ubuntu 24.04
WSL2 GNU binaries sequentially. Both target x86-64 with Rust 1.99.1,
release defaults, default features and no custom CPU flags. Use the
[benchmark](../../crates/audio/resample/examples/reader_bench.rs) with
the reader at `cbe85f9` (base) and the [shared helper](../../crates/audio/resample/docs/adr/0005-tap-distance.md)
(shared). For each, run the example with and without `-- --interleaved`.
Warm up both paths and alternate timing order across nine trials each.
Run three series, reversing or rotating the four executable and layout
combinations. Keep compilation and tests off the build host during timing.

The [per-run results](resample-controlled.csv) give minimum, median and
median absolute deviation (MAD) in ns per frame, with rates rounded to
four decimal places for display. Each row repeats the CPU samples for
the entire invocation. Sample the Windows host's total processor time
every second, including for WSL. Two readings before each invocation
were 0–4%. During execution, including the benchmark, the Windows median
was 13% (2–32%) and the WSL median was 12% (2–27%). These are low-load
starts on shared hardware, not continuous CPU isolation.

All candidate clip medians fit the modeled budget. Values below are
medians of three clip medians, pairs / dynamic, in ns per stereo frame.

| Rate | Budget | Windows | WSL |
| ---: | ---: | ---: | ---: |
| 0.5 | 208.3 | 90.3 / 80.8 | 84.4 / 92.4 |
| 48000 / 44100 | 208.3 | 95.0 / 124.1 | 92.8 / 105.4 |
| 1.95 | 208.3 | 154.9 / 168.3 | 151.2 / 168.8 |
| 1.999 | 208.3 | 156.7 / 167.1 | 154.4 / 170.8 |
| 3.95 | 411.5 | 288.1 / 309.8 | 279.1 / 312.0 |
| 8.70748299319728 | 907.0 | 607.0 / 805.4 | 595.1 / 665.9 |
| 16.47 | 1715.6 | 1130.6 / 1181.3 | 1112.9 / 1217.7 |
| 32 | 3333.3 | 1019.8 / 961.4 | 1020.7 / 998.0 |

The example favored dynamic indexing in all three Windows series at
0.5× and 32×. WSL agreed at 32× and favored pairs at 0.5×. A separate
consumer linked both readers and rotated the four combinations within
one process for 24 trials after warmup. It compared every mixed frame
by bits at 0.5, 1.95, 2, 4, 8, 16 and 32×. All matched. At 32× it
favored pairs on Windows (891.4 / 1144.4) and WSL (948.3 / 1230.3).
Host load started at 0–1% and ranged from 7–20% and 0–32% respectively.
The interface ranking depends on the compiled caller.

Across all example rates and layouts, the largest median increase from
sharing the formula was 3.2% at 8× on Windows pairs. WSL showed 0.8%
there. In the separate consumer some small differences changed direction
and WSL pairs at 8× rose from 280.5 to 294.0 ns. No broad slowdown was
observed. These measurements cannot establish identical timing.

## Four consecutive stereo outputs · 2026-12-21

Keep the current reader. Run `python tools/verification/positions.py`
with default features. The [study](../../tools/verification/README.md)
checks bits at measured positions, source edges, short groups, odd tails
and a rate switch. It rotates four paths over twelve trials on resident
planar stereo. Times include mapping, tap selection, interpolation,
gathers and stores. They exclude disk access, looping and mixing.

Compare the lower of the two grouped medians (inline and outlined) to
the lower of the two existing medians (two mono reads and one stereo
read). On a Ryzen 9 5900X no grouped median won across 120 combinations
of five rates, six block lengths, Windows and WSL2, and Rust 1.90.0 and
1.99.1. CPU busy during these runs was 4.7–8.7%.

On [native Linux ARM64](https://github.com/transit-audio/transit-libs/actions/runs/50827985348)
both Rust 1.90.0 and 1.100.1 favored grouping at 1.088 and 3.7 for
blocks of 4, 7, 16, 32, 128 and 512 frames. Neither favored grouping
at the other three rates. This compares medians without a significance
threshold. The table shows minimum / median / MAD in ns per stereo frame
on Neoverse-N2, Rust 1.100.1, block length 128, 25.3% CPU busy.

| Rate | Existing stereo | Four outputs inline |
| ---: | ---: | ---: |
| 0.919 | 73.33 / 73.67 / 0.27 | 106.03 / 106.36 / 0.22 |
| 1.088 | 127.47 / 127.71 / 0.22 | 122.74 / 123.18 / 0.20 |
| 2 | 119.83 / 120.14 / 0.29 | 192.06 / 192.60 / 0.20 |
| 3.7 | 380.28 / 380.74 / 0.27 | 370.67 / 371.68 / 0.59 |
| 8 | 416.54 / 420.33 / 1.23 | 730.37 / 730.80 / 0.20 |

The exact strides lose the existing table shortcut. The debugger found
no matching four-lane f32 multiply in the outlined ARM64 function on
either compiler. The small fractional-rate wins do not establish SIMD
execution or justify a block-size dispatch rule.
