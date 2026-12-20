# Transit math migration record

**Source** · [Transit crates/math](https://github.com/transit-audio/transit/tree/95fdb46a67ac44a7da0a510f4e645a7d28f361fd/crates/math)
at `95fdb46a67ac44a7da0a510f4e645a7d28f361fd`,
Git tree `7379fe7cfbc033c4a909f02af48c4cf134a40f76`.
Transit Libraries documentation baseline `37eefe1`. This map specifies the
extraction. See the [local verification results](windows-verification.md). Downstream adoption remains pending.

## Recovering the baseline

From a Transit clone containing the pinned revision, export the original
math directory outside this workspace.

~~~sh
git -c core.autocrlf=false archive --format=tar -o baseline.tar 95fdb46a67ac44a7da0a510f4e645a7d28f361fd:crates/math
~~~

[source.json](source.json) records the commit, tree and SHA-256 of every file.
Its pin digests cover the ordered scalar and FFT `("label", 0x…)` tuples from
the original tests, joined by one LF with no trailing newline. The
[policy check](../../tools/check.py) compares the extracted tuples against those
digests and regenerates all four text fixtures against their original hashes.
Routine verification needs neither the archive nor a full Git history.

## Imports

Replace each prefix below and retain the listed item names. No aggregate
`transit-math` package is planned here.

| Original prefix under `transit_math::` | Destination | Items |
| --- | --- | --- |
| `f32::`, `f64::` | `transit_math_portable::{f32, f64}` | Preserve the respective modules including `f32::powf`, `f32::tanh` and `f64::pow` |
| `consts::` | `transit_math_portable::consts` | `LOG2_E`, `LOG2_10`, `LOG2_E_F64`, `LOG2_10_F64` |
| `consts::` | `transit_audio_gain::consts` | `DB_TO_LOG2`, `LOG2_TO_DB`, `DB_TO_LOG2_F64`, `LOG2_TO_DB_F64` |
| `fft::` | `transit_math_fft::*` | `Complex`, `Float`, `FftError`, `MIN_LEN`, `MAX_LEN`, `is_supported`, `twiddle_len`, `twiddles`, `forward`, `inverse`, `forward_real`, `inverse_real` |
| `gain::` | `transit_audio_gain::*` | `MIN_DB`, `MAX_DB`, `db_to_gain`, `db_to_gain_f64`, `db_to_gain_f64_unrounded`, `gain_to_db`, `pan_gains` |
| `gain::` | Caller policy | `FADER_CAP_DB` (+12), `TRIM_CAP_DB` (+24), `CLIP_CAP_DB` (+48) exist only in library tests. Pass a numeric cap in dB. Only these three values carry the faithful rounding guarantee for narrowed double-input gain. |

## File ownership

| Source relative to crates/math | Destination and adaptation |
| --- | --- |
| src/lib.rs, Cargo.toml | Separate roots and manifests. Retain safety and storage contracts. |
| src/f32.rs, src/f64.rs, src/consts.rs | math/portable, except the four dB factors in audio/gain |
| src/fft.rs, tests/fft_*.rs, tests/fft_support/ | math/fft. Use portable imports and an independent allocation probe. |
| src/gain.rs, tests/gain*.rs, tests/near_tie.rs, tests/common/dd.rs | audio/gain. Move cap names to test fixtures. |
| tests/tables.rs, tests/accuracy.rs, tests/identities.rs | math/portable. Route dB identities to audio/gain. |
| tests/common/mod.rs | Keep only required helpers per package, including the FFT hash helper. |
| reference.py, f64_reference.txt, gain_grid.txt, pan_grid.txt | Separate scalar and audio generation with their corresponding data. |
| fft_reference.py, fft_reference.txt | math/fft reference suite |
| examples/bench.rs, examples/fft_bench.rs | Split scalar and gain cases. Keep FFT comparisons with math/fft. |

## Reconciliation before cutover

Record the capture revision, per-file SHA-256, destination, changes and evidence
with the extraction. Compare the recorded source commit to a named candidate
revision, including additions and deletions in crates/math, workspace dependencies,
lockfile, numerical ADRs and downstream callers. Record both revisions even for
an empty diff. Repeat before cutover.

For each delta record path, classification (documentation, test, compatible
addition, numerical change, application policy or unresolved), disposition,
owner and verification. Port relevant fixes separately. Block adoption on
unresolved changes or missing parity evidence. Check mix, model, dynamics,
resampling, playback tests and DSP benchmarks against released or
[pinned](../adr/0013-pinned-adoption.md) packages.
A temporary Transit-only facade can re-export the modules and retain caller
policy until old imports disappear. Remove duplicate arithmetic after parity.
Keep this work independent of Transit 0.8.0.
