# Musical-time precision and preparation

Follow-up to the [conversion review](musical-time-review.md).
Investigation only. See the [preparation results and legacy rule](tempo-preparation.md)
for the next stage of this study.

## Tempo meaning comes first

At 48 kHz the following inputs give different answers even with flawless
arithmetic. Decimal means the entered number as a rational. Binary means
the exact rational represented by its nearest binary64 value.

| Input | Operation | Decimal | Binary | Current Transit |
| --- | --- | ---: | ---: | ---: |
| 120.1 BPM, tick 1,201 | First eligible frame | 30,000 | 30,001 | 30,000 |
| 67.2 BPM, tick 7 | Nearest frame | 313 | 312 | 313 |

The stored 120.1 is slightly low. The crossing lies about 1.42 × 10⁻¹²
frames after 30,000. The stored 67.2 is slightly high, putting the second
case about 1.32 × 10⁻¹⁴ frames below 312.5. Both placement rules still
round exact halves away from zero. They disagree on whether a half exists.

At [Transit c9959eae](https://github.com/transit-audio/transit/tree/c9959eae958fda25207facde59f2d5506c92405d/crates),
ui-studio/src/tempo_edit.rs parse_bpm rounds typed tempos to hundredths.
The test in ui-studio/src/tempo_tests.rs:734 preserves imported precision
when the field opens and closes. Engine curves in engine/src/cmd/event_more.rs
produce binary64 values. MIDI file import in midi/src/smf.rs derives BPM
from integer microseconds per quarter. A displayed hundredth cannot
identify the original source of a stored value.

**Recommendation.** Carry explicit rates into one conversion contract.
Use H/100 for authored hundredths, 60,000,000/U for an original MIDI
period U and the exact supplied binary64 value for a computed tempo.
Do not reconstruct these distinctions by formatting floats. The DAW
owns persistence and migration. For legacy values with only bits, prefer
preserving those bits as the default interpretation. Make any rule
recovering authored hundredths a separate, versioned DAW decision.
Even exact agreement with a hundredth re-encoded as binary64 cannot prove
how it was authored. Preserve stored sample positions on load.

### Scale of the choice

Sweep 60.00–180.00 BPM in hundredths and ticks 1–61,440, positive only.
Select exact decimal integer frames for eligibility and exact decimal
half frames for nearest placement. Counts in the last two columns compare
the same Transit baseline to each interpretation. This deliberately
selects thresholds and cannot estimate project-wide failure frequency.

| Hz | Operation | Cases | Decimal vs binary | Current vs decimal | Current vs binary |
| ---: | --- | ---: | ---: | ---: | ---: |
| 44,100 | Ceiling | 1,605,926 | 314,999 | 122,454 | 278,679 |
| 44,100 | Nearest | 779,772 | 187,504 | 57,212 | 162,648 |
| 48,000 | Ceiling | 1,776,641 | 315,949 | 131,721 | 322,898 |
| 48,000 | Nearest | 180,379 | 43,879 | 13,457 | 37,064 |
| 96,000 | Ceiling | 1,957,020 | 362,067 | 146,755 | 365,746 |
| 96,000 | Nearest | 172,269 | 46,316 | 16,041 | 39,771 |

Decimal agrees more often in this selected set. Neither choice gives
blanket parity. Test both examples on save, reload, edit and migration.

## Keeping queries bounded

Suppose a segment starts at integer tick T and exact frame S with positive
reduced rate p/q frames per tick. For **integer** input and **integer**
output, both directions can use a small record even when the denominator
of S is large.

- Form z = 2qS. Store C = 2 floor(z) if z is integral, otherwise
  C = 2 floor(z) + 1.
- For tick t, project (C + 4p(t − T)) / (4q).
- For frame n, project (4pT + 4qn − C) / (4p).
- Choose floor, ceiling or signed nearest from quotient and remainder.

Comparing the true forward result to any half-integer
k/2 compares z to kq − 2p(t − T), an integer. The inverse comparison
similarly compares z to 2pT + 2qn − kp. Replacing z with C/2 keeps
every comparison to an integer, including equality. Integer boundaries
are the even k cases. The same record therefore serves both downstream
gates. It does not recover fractional phase.

For binary64 BPM 5–1000 write B = m / 2^e with a 53-bit significand
and 43 ≤ e ≤ 50. At integral sample rates through 768,000, p before
reduction is R × 2^(e−4) < 2^66 and q = m < 2^53. At the studied
minimum rate of 8,000 the minimum scale is 1/2 frame per tick. For
positions up to 2^40 frames from zero, absolute ticks are at most
2^41 and differences at most 2^42. The forward numerator is below
2^111 in magnitude. The inverse bound is smaller. Signed 128-bit
query intermediates suffice. Check equivalent bounds on other input
ratios. This proof does not cover preparation or arbitrary i64 inputs.

**Never propagate C as the next exact origin.** At 48 kHz use one tick
at 144 BPM, one at 120, then two at 144. The second segment begins at
125/6. Its query representative 20.75 gives the same integer projections
there. Propagating that representative into the third segment rounds
the final position to 87 instead of the correct 88 at 87.5.

## What preparation still needs

The [executable probe](../../tools/tempo_contract.py) accumulates a
lower bound by flooring each exact duration in units of 2^−P frames.
Each discarded nonzero remainder adds one unit of strict uncertainty.
If the interval straddles a decision point, try a parallel exact fraction
while its numerator and denominator fit signed 128 bits. The probe uses
an unbounded rational reference for the rest. It simulates the size of
the prefix state. It does not bound scratch arithmetic or runtime cost.

| 48 kHz sequence | Ambiguous P=64 | Ambiguous P=96 | Still unresolved after small prefix, P=96 |
| --- | ---: | ---: | ---: |
| 10,000 steps of 480 ticks, 90 + 60 × (i/10,000) BPM | 6,131 | 0 | 0 |
| 10,000 one-tick steps alternating 144 and 120 | 6,665 | 6,665 | 0 |
| 49 complementary segments | 2 | 2 | 2 |

For the last sequence, take each prime B from 61 through 179 for one
tick, then each in the same order for B−1 ticks, then one tick at 120.
Each complementary pair contributes 3,000 frames. The exact prefix
returns to an integer after its denominator has exceeded the small
representation. The linear sequence ends with a 357,161-bit denominator.
Simply increasing precision cannot reliably recognize exact equality.

**Preparation requirement.** Prepare outside rendering. Resolve uncertain starts exactly
or report a preparation failure before the map is installed. Measure
preparation time and memory on dense maps, including prefixes that
return to exact equality. Preserve exact origins for subsequent segments.
Keep transport, clock selection, map replacement and error recovery in
Transit. No arbitrary-precision dependency is approved by this experiment.

## Reproduction

Run `python tools/tempo_contract.py` with assertions enabled. Python
3.12.14 on Windows and 3.10.12 on Linux (WSL), x86-64, agreed. The
probe checks 46,550 forward and 139,650 inverse queries against exact
fractions, including signed positions and near-boundary origins. These
are per-segment projections, without segment lookup or audio execution.

For the Transit columns use the isolated time source setup from the
[review](musical-time-review.md#reproduction-and-decision-gates). For
hundredth H, let p = 100R and q = 16H. Visit positive multiples of
q/gcd(2p,q) up to 61,440. At integer crossings install a change to 120
at that tick, read render_span from zero past the boundary, then remove
the change. At halves use tick_to_samples. Compare H/100 to the decoded
binary64 significand and exponent by integer cross multiplication.
Windows MSVC release runs on Rust 1.90.0 and 1.99.1 agreed. No native
ARM, hardware, full workspace or integrated consumer rerun for this study.
