# Windows extraction checkpoint

2026-12-13 · [Source revision and hashes](source.json) · [API and file map](transit-math.md)

Windows 10.0.26300, AMD Ryzen 9 5900X, x86_64-pc-windows-msvc,
rustc 1.99.1 (58cf8f9c3, LLVM 23.1.1), CPython 3.12.14.
Default package features, no custom Rust flags. The Python launcher on PATH
was unavailable, so the checks used the bundled Python directory first on PATH.
The offline lock attempt lacked stats_alloc. After network access was granted,
`cargo generate-lockfile` and `cargo fetch --locked` succeeded.

## Commands and results

The following passed locally. Each workspace test profile passed 49 tests
including three README examples. The separate package totals were 11 portable,
12 FFT and 26 gain. The ignored FFT table printer is a capture utility.
The other ignored test ran separately in release.

~~~sh
python tools/check.py
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --locked --release
cargo test -p transit-math-portable --locked
cargo test -p transit-math-fft --locked
cargo test -p transit-audio-gain --locked
cargo test --release -p transit-audio-gain --locked --test near_tie -- --ignored --nocapture
cargo doc --workspace --no-deps --locked
cargo tree --locked --target all --all-features -e normal,build,features
python tools/consumers.py
~~~

Compile only, without target execution, also passed.

~~~sh
cargo check --workspace --lib --target thumbv7em-none-eabihf --locked
cargo check --workspace --lib --locked --target x86_64-unknown-linux-gnu --target aarch64-apple-darwin --target wasm32-unknown-unknown
~~~

## Numerical evidence

The original math snapshot matched the recorded tree. Before removal the
[policy check](../../tools/check.py) verified every captured file, compared the
35 scalar and 98 FFT pins, and ran each package generator with Python isolation
in a temporary directory. All four generated files matched both copies and
their recorded SHA-256. The scalar generator rounds decimal logarithms to binary64
before interpolation and uses decimal exponentiation. At index 99 of the 256-point
logarithm grid the rounded input ended in 5587 instead of the captured 5588.
The generator fixes only that input to its historical bits and recomputes all
three references. No expected output or production arithmetic changed.

For an isolated baseline, extract only src, tests and examples from the
[historical archive](transit-math.md) to target/baseline.
Use a standalone Cargo.toml with an empty workspace, package
transit-math 0.1.0, edition 2024, publish false, libm =0.2.16 and development
dependency rustfft =6.4.1. No upstream workspace or runtime is needed for the
selected tests. These 26 baseline tests passed against the same scalar, FFT,
gain and midpoint expectations as the split packages.

~~~sh
cargo test --manifest-path target/baseline/Cargo.toml --offline --release --test tables --test fft_pinned --test gain --test gain_f64
cargo build --manifest-path target/baseline/Cargo.toml --offline --release --examples
~~~

The extracted tests covered scalar accuracy and identities, gain and pan grids,
monotonicity and rounding midpoints. The exhaustive survey screened 2,236,612,609
inputs with 173 candidates and 34,129 double-double checks including samples.
It reported zero misses. This observation leaves the documented bounds unchanged.
All 96 FFT combinations and both twiddle hashes passed, as did DFT, scaling,
round-trip, table reuse and error checks. The stats_alloc probe counted zero
allocations, reallocations and deallocations across valid and rejected calls
to all five entry points at the minimum and maximum sizes in both precisions.

## Dependencies and packaging

Only portable resolves libm 0.2.16 directly (MIT, default and arch).
FFT and gain each resolve only portable directly. The development-only
stats_alloc 0.1.10 (MIT, default) instruments the FFT test binary.
Rustfft 6.4.1 (default, avx, sse, neon) supplies comparison transforms.
Its graph uses num-complex and num-integer (default, std), num-traits
(default, i128, std), autocfg for build probes, primal-check, strength_reduce
and transpose. These comparison dependencies offer MIT or Apache-2.0.
No optional package features or extra production build dependencies resolved.

The [consumer check](../../tools/consumers.py) uses the cached locked sources
and Cargo archives without lockfiles, verifying every packaged file against the
checkout plus Cargo-generated metadata. It tested the unpacked packages outside
the repository and created three separate version-only consumers using a temporary
directory source, fresh lockfiles and clean Cargo home. README examples and
bit tests passed in both consumer profiles. The normal graphs contained only
the intended packages and backend features. Rustup warned about canonicalizing
the user home under sandbox restrictions. All commands completed successfully.

## Benchmark comparison

[Paired results](windows-benchmarks.csv) report each harness's median of five
release runs. Ratios above one mean the extraction took longer. Initial runs
measured the capture first. Repeats measured the extraction first using the
same built executables, five more pairs for scalar and gain and one more for
FFT. Some runs overlapped other verification work on this shared machine.

~~~sh
cargo bench --workspace --locked --no-run
target/baseline/target/release/examples/bench.exe
cargo bench --locked --bench portable
cargo bench --locked --bench gain
target/baseline/target/release/examples/fft_bench.exe
cargo bench --locked --bench fft
~~~

Scalar and gain use 64 passes over 4,096 evenly spaced inputs per run.
Trig inputs span ±10, exponential inputs ±20, positive inputs 0.0001 through
100, gain inputs −143 through +48 dB and pan inputs ±0.99. FFT sizes are
256, 4,096, 65,536 and 524,288. Samples follow the deterministic modular
sequence in the [benchmark](../../crates/math/fft/benches/fft.rs), with
max(4, floor(4,000,000 / n)) transforms per run and one table fill per run.

The largest f64 complex forward transform took 2.86× and 1.48× the captured
time. The unchanged rustfft control at 65,536 f64 points also took 2.11× and
1.82×. The f32 tangent ratio varied from 0.60× to 2.66×. Comparing non-comment
FFT source and benchmark lines showed only crate attributes and imports changed.
These measurements cannot isolate the effect of extraction.

### Follow-up before retiring the snapshot

The CPU 20 series in the same CSV used the same machine, compiler, profiles
and inputs. The benchmark processes inherited Windows affinity mask 0x100000.
Each figure is again a median of five runs. Series 1 ran the original first,
series 2 the extraction first. The largest f64 complex forward transform took
0.52× and 1.02× the original time. Across the 26 scalar and gain rows the
median ratio changed from 0.31× to 2.10×. Affinity did not isolate this shared
host from scheduling noise.

Comparing both FFT executables with `llvm-objdump -d --no-show-raw-insn`
found the same instruction sequence. All 247 differing instructions used
different RIP-relative displacements. Of these, 149 loaded addresses and
the remaining 98 referenced identical eight-byte scalar values. The earlier
slowdown did not reproduce consistently. The extraction passes the numerical
checks. These timings do not establish equal throughput or a speedup.

## Cross-platform verification

This record covers the initial local run. See the
[CI matrix](../../.github/workflows/verify.yml) for subsequent qualification.
The [first matrix run](https://github.com/transit-audio/transit-libs/actions/runs/49166265528)
exposed two Rust 1.90 test issues. Windows and Linux release compared different
NaN signs for a negative square root. The test now classifies the materialized
output bits. On macOS ARM64 a signaling NaN reached the gain test's negative
control through min. Only that control now uses a quiet NaN. The original
inputs still have to produce positive zero in every gain conversion.
The affected release tests passed locally with Rust 1.90 after these changes.

The [corrected run on main](https://github.com/transit-audio/transit-libs/actions/runs/49168098737)
passed all six jobs on Windows x86-64, Linux x86-64 and macOS ARM64 with
Rust 1.90 and stable. Each ran both test profiles, compiled the ARM libraries
and verified packaged consumers. Reconcile upstream separately before adoption.
No downstream build or publication was performed.
