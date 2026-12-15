# Fractional reader extraction · 2026-12-15

## Reproduction

The [manifest](resample.json) records SHA-256 for all 12 files in
[Transit crates/resample](https://github.com/transit-audio/transit/tree/bb7ccf56619dc34f5ad1c6dfa6c91591b1712aed/crates/resample)
at `bb7ccf56619dc34f5ad1c6dfa6c91591b1712aed`.
The Git tree is `bed7cc8e674b5ef2227a67c44591a09407835380`.
Recover the source from the pinned Transit revision and verify the file hashes.

For a standalone reference, copy the captured Rust sources unchanged into
a temporary Cargo project with edition 2024, package name `transit-resample`,
the original std feature enabled and `transit-math-portable` renamed to
`transit-math`. This compares storage and reader arithmetic using the same
math backend in both builds. It does not exercise the Transit application.

| Original | Destination and change |
| --- | --- |
| `src/read.rs` | [Reader](../../crates/audio/resample/src/read.rs) uses portable floor and ceil. Preserve frame adapters, ascending taps and final scaling. |
| `src/table.rs` | [Table](../../crates/audio/resample/src/table.rs) uses portable sine and square root. Replace new, default and shared construction with borrowed arrays. Initialize the last delta explicitly. |
| `src/lib.rs`, manifest | [Package](../../crates/audio/resample/README.md) is always no_std. No heap, lazy global or runtime dependency. |
| Tests and examples | Retain acceptance, exactness, streaming, reference kernel and benchmark. Use stats_alloc in a single-test process for preparation and reads. Preserve the counting-source check. |

For long streams rebase the frame index to keep the position magnitude below
2^35 when relying on the passband margin. The accepted limit of 2^50 leaves
only two fractional bits. Compute each position from an integer index to
avoid cumulative drift. See [MAX_POSITION](../../crates/audio/resample/src/read.rs).

## Bit comparisons

On Windows x86-64 MSVC with Rust 1.99.1, both debug and release matched all
16,386 f32 table words and 229,488 cases for tap ranges, direct indices and
mono sample bits. Use the [pin test](../../crates/audio/resample/tests/pins.rs)
input sequence. Compare 16,384 positions `i / 8 − 0.375` starting at i = 0,
both position limits, −16, −15.99, both binary64 neighbors of 16, NaN and
positive infinity. Cross with the smallest positive subnormal rate, 0.5,
44100/48000, 1 and its two neighbors, 1.5, 2, 4, 16.47, 32, its next larger
neighbor, zero and NaN.

The permanent subset pins eight outputs and FNV-1a `f6b63835f120fa56`
over the table and deltas. The manifest hashes the ordered position, rate
and output literals separated by spaces, one triple per LF without a final LF.

## Quality

The release [convergence example](../../crates/audio/resample/examples/acceptance.rs)
doubled grid density on Windows. Largest grid change was 0.081 dB. The
acceptance test also refines the source decision's known worst points.

| Measurement in dB | Refined f32 in convergence run | Limit |
| --- | ---: | ---: |
| Passband below 1 | −73.503 | −73 |
| Passband above 1 and below 1.5 | −73.523 | −73 |
| Passband 1.5 through 32 | −78.623 | −78 |
| Alias above 1 and below 1.5 | −74.288 | −73.5 |
| Alias 1.5 through 32 | −78.496 | −78 |

## Cost

These figures cover the initial extraction. See the
[follow-up measurements](resample-performance.md) for the optimized reader.

Windows build 26300, Ryzen 9 5900X, Rust 1.99.1 MSVC, release defaults,
no custom CPU flags. The [benchmark](../../crates/audio/resample/examples/reader_bench.rs)
reads 48,000 interleaved stereo frames starting at 1024.25 with step q.
Each column gives the median of five runs in ns per frame. Run order was
original, extracted, extracted, original. Other checks ran concurrently.

| q | Original 1 | Extracted 1 | Extracted 2 | Original 2 |
| ---: | ---: | ---: | ---: | ---: |
| 0.5 | 140.6 | 135.1 | 133.9 | 145.3 |
| 1.05946 | 338.8 | 321.4 | 318.8 | 342.0 |
| 2 | 609.1 | 631.2 | 562.1 | 608.4 |
| 4 | 1216.5 | 1169.9 | 1071.5 | 1208.0 |
| 16.47 | 4847.1 | 4342.5 | 4378.6 | 4801.4 |
| 32 | 8969.8 | 8519.2 | 8522.2 | 9714.6 |

At q = 2 the first slowdown reversed on the second run. No repeatable
regression established. At q = 32 the extracted reader alone took about
41% of one core. The upstream whole-clip target is 16% there. Both versions
exceeded the target at every measured rate above 1. Repeat under controlled
load and measure the whole path before making a latency or throughput claim.

After the test suites finished, reversing the order gave 34–36% at q = 32
for the extracted reader. Restricting both processes to logical CPU 4 gave
49–51%. Half-rate results also moved with the host load. A final single
executable alternated the two implementations in original, extracted,
extracted, original order five times per rate. Median ns per frame from ten
integer measurements per implementation were as follows.

| q | Original | Extracted |
| ---: | ---: | ---: |
| 0.5 | 125.5 | 123 |
| 1.05946 | 218 | 247 |
| 2 | 511.5 | 444.5 |
| 4 | 980.5 | 905 |
| 16.47 | 3731.5 | 3357.5 |
| 32 | 7256 | 7050 |

At q = 1.05946, ranges overlapped (211–323 and 202–324 ns). Profile the
widened kernel just above unity and at high rates on an isolated host.
These measurements do not establish equal throughput or a speedup.

## Verification commands

Windows x86-64 MSVC, Rust 1.99.1 with default features. Production resolved
only portable and libm 0.2.16 with default and arch. The first release build
hit MSVC LNK1104 because the convergence executable was running. The rerun
used a separate target directory and passed.

~~~sh
python tools/check.py
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --locked --release
cargo test -p transit-audio-resample --locked -- --nocapture
cargo doc --workspace --no-deps --locked
cargo tree -p transit-audio-resample --locked --target all --edges normal,build,features
cargo run --locked --release -p transit-audio-resample --example acceptance
cargo build -p transit-audio-resample --locked --release --example reader_bench
cargo +1.90.0 check --workspace --all-targets --locked
cargo +1.90.0 test -p transit-audio-resample --locked --test pins --test realtime
cargo +1.90.0 test -p transit-audio-resample --locked --release -- --nocapture
~~~

Both Windows workspace profiles passed 65 tests including doctests.
The package passed 15 integration tests and one doctest. Windows rustdoc
used warnings as errors. Rust 1.90 ran the full reader release suite and
the debug pin and allocation tests. The gain exhaustive survey and FFT pin
printer remained ignored.

Ubuntu under WSL, x86-64 GNU Rust 1.99.1, passed the workspace format,
check, Clippy and documentation commands above and all 65 tests in each
profile. Windows `python tools/consumers.py` passed for all four archives.
It tested the unpacked reader in debug and ran the independent slice example
and pin tests in both profiles with a separate lockfile. The reader manifest
and README subsequently had only line endings normalized. The other package
files matched the tested archive byte for byte.

Compile checks only, using Windows Rust 1.99.1 as host.

~~~sh
cargo check --workspace --lib --target thumbv7em-none-eabihf --locked
cargo check -p transit-audio-resample --lib --target aarch64-apple-darwin --locked
cargo check -p transit-audio-resample --lib --target wasm32-unknown-unknown --locked
~~~

Before adoption, reconcile the recorded source again. Run the complete CI
matrix, verify the published portable dependency and compare disk and playback
outputs in Transit. No Transit checkout is needed for routine library tests.
