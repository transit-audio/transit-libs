# First release checklist

**Publication is on hold.** Check the [workspace inventory](../README.md)
and record the candidate version from each package manifest. Use a separate
release record per package under [ADR 0003](adr/0003-releases.md).
[Adoption at a pinned commit](adr/0013-pinned-adoption.md) is a separate
decision and supplies no registry verification.

## Provenance hold

Publication is on hold for every package. Review the [source record](../ATTRIBUTION.md)
and [archive checks](adr/0007-source-credit.md) before seeking approval.
Prior verification does not qualify modified packages.

Check the [production dependency graph](architecture/dependencies.md)
on the candidate revision. Packages without production dependencies can
qualify independently. FFT, gain, resample and loudness need a verified
portable release before registry adoption. Verify musical time with its
[caller resource policy](adr/0019-explicit-policy.md) and include allocation
requirements in consumer checks.

## Original three packages as of 2026-12-15

The [reader verification](migrations/resample.md) tracks the new resampler
separately. The earlier CI results below do not cover it.

| Check | Evidence and limits |
| --- | --- |
| Execution | [Pre-replacement CI](https://github.com/transit-audio/transit-libs/actions/runs/49170050078) passed all six jobs on Windows x86-64, Linux x86-64 and macOS ARM64 with Rust 1.90 and stable. This predates the independent replacements. |
| Compilation | The CI matrix checks libraries for `thumbv7em-none-eabihf`. No execution claim for that target. |
| Numerical parity | [Windows record](migrations/windows-verification.md) and [import checklist](math-import.md) cover pins, accuracy, allocation probes and the separate exhaustive survey. Timing variance prevents an equal-throughput claim. |
| External use | The [consumer harness](../tools/consumers.py) verified unpacked packages and isolated debug and release consumers locally. Each resolved libm 0.2.16 with default and arch. This uses a directory source. Registry resolution remains open. |

Local documentation review used Rust 1.99.1 on `x86_64-pc-windows-msvc`
with default features. The following passed with `RUSTDOCFLAGS=-Dwarnings`
for rustdoc. The ignored exhaustive survey and pin printer were skipped.

~~~sh
python tools/check.py
cargo fmt --all -- --check
cargo doc --workspace --no-deps --locked
cargo test -p transit-audio-gain --locked
cargo test -p transit-audio-gain --locked --release
python tools/consumers.py
~~~

After the consumer run, four links to decisions outside the archives were
changed to pinned repository links. Rebuilt with
`cargo package --workspace --offline --no-verify --allow-dirty --exclude-lockfile --locked`
and checked all 16 local or pinned Transit Libraries links against archive
entries or Git objects. Repeat consumer tests on the clean release commit.

## For each release candidate

- [ ] Record package, version, clean commit, archive checksum and release notes.
  Compare the public API and numerical promises with the [review](architecture/extraction-review.md).
  Document affected consumers, migration and any superseding decisions.
- [ ] Run [workspace checks](../AGENTS.md), package tests and the
  [target matrix](architecture/numerics.md) on that commit. Record toolchains,
  features, flags, skipped tests and benchmark evidence. Investigate changed bits.
- [ ] Inspect the archive manifest, files, both licenses, notices and credits.
  Check resolved dependencies and features, including development-only tools.
  Run [external verification](adr/0004-verification.md) and attach results.
- [ ] Obtain explicit approval for the named package and version before publication.
- [ ] Release portable before any of its dependents. From a fresh consumer without source replacement,
  resolve its exact registry version, check the backend graph and run its pins
  in both profiles. Record the registry checksum and result.
- [ ] Only then consider FFT, gain, resample and loudness independently. Test each against registry
  portable and repeat consumer verification after its own approved release.

Transit adoption requires a separate [comparison and downstream run](migrations/2026-12-15.md).
