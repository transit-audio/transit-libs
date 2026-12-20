# Musical time before extraction

**Maintainer rulings, 2026-12-20.** Keep signed nearest placement,
separate boundary comparisons and existing editing policies. Use one
mathematical contract for the library and its DAW integration. The
[preparation study](tempo-preparation.md) defines the candidate ratio,
limits and legacy rule. The API and DAW migration remain open. See the
[initial audit](primitive-review.md#musical-time).

## Current paths

Source baseline [Transit c9959eae](https://github.com/transit-audio/transit/tree/c9959eae958fda25207facde59f2d5506c92405d/crates).
Paths below are relative to its crates directory. A frame here means one
audio sample position across all channels. A quarter is 960 ticks, regardless
of meter. BPM counts quarter notes per minute.

| Consumer | Arithmetic and choice |
| --- | --- |
| time/src/tempo.rs:245–328, time/src/lib.rs (to_samples) | Sum binary64 segment lengths in order. Multiply by samples per tick forward, divide the residual by that scale backward. Whole positions round nearest, ties away from zero. NaN maps to zero and overflow saturates. A negative position extends the initial tempo. |
| mix/src/click.rs:77–81, mix/src/midi.rs:391–392, engine/src/cmd/event_more.rs:797–798 | Place beats, note edges and edit endpoints by nearest sample. MIDI may first snap a clip origin to a whole tick. |
| engine/src/retime.rs:32–96, playback/src/player/audio/tempo.rs | A cached table and linear scans preserve fractional ticks through old inverse and new forward maps. At a join, forward evaluates the preceding segment end and inverse selects the new start. Retime rounds once. Playback retains a fractional residual across moves. See Transit ADR 0066. |
| time/src/tempo.rs:101–123, mix/src/tempo_split.rs:36–49, mix/src/automation.rs:252–279 | Split at ceiling of forward tempo and meter positions. Render lookup clamps the inverse upward to changes considered due, then floors ticks to select tempo, meter and bar. A followed transport has separate logic. |
| engine/src/punch_edges.rs:228–233 | Estimate nearest tick, then advance if its unrounded position is earlier than the edge. Searches for the first tick at or after a sample. |
| time/src/grid.rs:134–166, time/src/format.rs:75–81, midi/src/ops.rs:60–74 | Timeline searches rounded sample lines with a corrected floor estimate and bar resets. Duration display subtracts rounded endpoint ticks. MIDI quantization compares swung lines in ticks. Both snap earlier on equal distance. |
| ui-studio/src/automation.rs:655–659, ui-studio/src/keys.rs:552–557, ui-studio/src/host/heard.rs:77 | Automation first rounds to ticks, then rounds the grid index. Piano roll rounds the absolute grid index before subtracting the clip origin. Both take halves away from zero. Heard-position projection uses fractional map conversion before rounding. |
| mix/src/follow_clips.rs:60–72,126–130, model/src/disk.rs:770–782 | Fractional inverse for clip following. Entry uses ceiling, elapsed content uses nearest, disk priming floors a followed-rate estimate before adding safety margin. |
| playback/src/player/midi_out/sync/timing.rs:30–32,229–282 | Locate searches rounded sixteenth positions. Clock searches fractional crossings, corrects an inverse estimate by forward comparison and uses a near-integer tolerance for delivery. |
| midi/src/smf.rs:117–139,461, engine/src/io/dawproject_export.rs:338 | File tick resolution uses wide integer nearest with positive halves up. File tempo rounds to integer microseconds per quarter. DAWproject export uses fractional quarters. File precision is a separate constraint. |
| engine/src/io/dawproject.rs:215,1015–1016, engine/src/io/dawproject_audio.rs:312–345 | Note import rounds beats to ticks before mapping endpoints. Audio import has its own fractional segment table with the retime join conventions. Include both in migration tests. |

## Disagreements reproduced

All individual examples use 48 kHz unless marked. Exact results for integer
BPM use the rational 3000/B samples per tick. No tolerance decides equality.

### Placement

- At 144 BPM tick 195 lies at 4062.5. Binary64 gives 4062.4999999999995.
  Current nearest returns 4062, exact nearest with halves away gives 4063.
  Negative tick −195 returns −4062 instead of −4063. At tick 3 the exact
  half 62.5 does round to 63. A 24,000-frame origin makes the tick-195
  offset round to 28,063.
- At 165 BPM sample ±100 is exactly ±5.5 ticks. The inverse returns
  ±5.499999999999999 and rounds to ±5 instead of ±6.
- At 135 BPM, 9/128 of a MIDI clock pulse equals 45/16 session ticks.
  Interpolation in playback/src/player/audio/follow.rs:473 (sample_of)
  gives 62.49999999999999. TempoMap::ticks_f_to_samples_f gives 62.5.
  These values round to 62 and 63. The exact result is 62.5. This
  exercises the conversion directly, without simulating a clock source.
- For a tempo edit from 120 to 144 BPM, old frame 4875 is tick 195.
  Engine Conversion::at, playback convert followed by to_samples, and
  UI kept_on_its_beat all return 4062. They share the same tie error.
  This case supplies no evidence that the three implementations diverge.
- At 144 BPM tick 9 rounds to 188. Insert an unchanged tempo at tick 2
  and it becomes 187 (187.49999999999997). A redundant split changed
  placement. This is a threshold crossing with tiny arithmetic error.
- Different operations can legitimately disagree. At 144 BPM tick 5
  is 104 + 1/6 frames. A nearest note belongs at 104. A change that must
  never start before its crossing belongs at 105.
- **Policy example from source.** At 120 BPM a quarter grid with no
  swing puts tick 480 at sample 12,000, halfway between 0 and 24,000.
  Timeline snap and MIDI nearest-line choose 0. The automation grid
  index rounds 0.5 to 1 and chooses 24,000 before any caller clamp.
  Preserve both behaviors unless evidence shows one is wrong for its
  editing operation.

Whole BPM 60–180, positive indices 1–61,440 in each direction, one tempo.
Counts are differences / exact halves. No other nearest mismatches and
no tick → nearest frame → nearest tick failures in 7,434,240 cases per rate.

| Hz | Forward | Inverse |
| ---: | ---: | ---: |
| 44,100 | 2,634 / 188,708 | 0 / 0 |
| 48,000 | 393 / 90,382 | 1,301 / 20,459 |
| 96,000 | 0 / 84,480 | 690 / 12,273 |

### Boundary ownership

- **Late change.** At 165 BPM change to 120 at tick 11. Exact frame
  200 becomes 200.00000000000003. The split moves to 201. Inverse at
  200 is 10.999999999999998. Both paths are late. At 90 BPM a change at
  tick 960 similarly starts at 32,001 instead of 32,000. With just a
  4/4 → 3/4 meter change at tick 3840, frame 128,000 still reports bar
  1 in 4/4 instead of bar 2 in 3/4.
- **Block-dependent state.** At 159 BPM change to 120 at tick 53.
  Exact frame 1000 becomes 1000.0000000000001. Starting at 999 with
  four frames returns a span of two with 159 BPM. Starting at 1000
  returns one frame with inverse tick 53 and 120 BPM. Frame 1000 gets
  different state under the two partitions. At 90 BPM tick 12,480
  reproduces this at frame 416,000. An upward clamp cannot correct both
  directions. This is a contradiction in the time queries used by the
  mixer. A four-frame test processor in an isolated DAW archive confirmed
  the first case through MixEngine::render_active. Its first two spans
  were [999,1001) at 159 BPM and [1001,1003) at 120. Starting at 1000
  delivered 120 immediately. A control at 100 BPM changing to 120 at
  tick 33 split correctly at frame 990. No hardware playback was tested.
- **Opposite sign.** At 114 BPM tick 19 lands exactly at 500. The punch
  predicate sees 499.99999999999994 < 500 and advances to tick 20.
  This matters for pedal restores, which use the first eligible tick.
  Other restores use nearest (19). The DAW's ticks_of returned (20,19)
  in an isolated test. In a simulated merged punch-in take, the DAW
  stored the CC64 release at tick 20. Its instrument received it at
  frame 526, 26 frames late. Sustain was still down at frame 500.
- **A genuine near miss.** With the binary64 predecessor of 62 BPM,
  tick 31 lies strictly after 1500 because 93,000/B > 1500. The map
  returns 1500 and activates there. Under an exact stored-value contract
  the first frame is 1501. An epsilon that fixes late joins can create
  early ones. The predecessor case depends on the BPM interpretation.
- **Editor policy.** At 120 BPM change to 90 BPM and 3/4 at tick
  3840 (frame 96,000). At 95,999 the stopped editor's governing_tempo
  and governing_meter (ui-studio/src/tempo_edit.rs:79–95) already
  select 90 and 3/4. Render lookup still reports 120 and 4/4. The
  editor takes the nearest tick under the drawn playhead and selects
  the last event at or before that tick. This allows a cursor parked
  on a rounded event position to edit that event. For example, tick 5
  at 144 BPM is placed at frame 104 but first due for rendering at 105.
  The comment “in effect at the playhead” is imprecise. Keep the editor
  behavior. Adopting render eligibility here would be a policy change.

For each exact integer crossing in the same sweep, install a tempo event
at that tick with value 120, including redundant events. Count splits
later than the exact frame and, among those, inverse lookups already at
or beyond the event tick on that frame. These are synthetic query counts,
not rates of audible failures or counts of distinct projects.

| Hz | Integer crossings | Late splits | Of those, inverse already due |
| ---: | ---: | ---: | ---: |
| 44,100 | 188,658 | 2,705 | 1,096 |
| 48,000 | 760,415 | 35,994 | 8,074 |
| 96,000 | 850,797 | 37,487 | 8,341 |

### Accumulation

Alternate 144 and 120 BPM every tick, starting with 144. Each pair is
exactly 275/6 frames. For the offset case first run 93.75 BPM for 2^34
ticks (32 frames each). The resulting origin is inside Transit's 2^40
sample limit. Measure the unrounded endpoint minus the rational result.

| One-tick segments | From zero, frames | From 2^39, frames | Whole-frame error at offset |
| ---: | ---: | ---: | ---: |
| 960 | −1.82e−11 | +0.01953125 | 0 |
| 96,000 | −1.07e−6 | +1.953125 | +2 |
| 960,000 | −5.06e−5 | +19.53125 | +20 |

At 2^39 the spacing is 1/8192 frame. Adding 125/6 there gains 1/24576
frame each time, while adding 25 is exact. This deliberately extreme
case demonstrates accumulation in a map scan. Repeatedly looking up the
same absolute position does not itself drift. Separately, adding 960
individually rounded one-tick durations at 144 BPM gives 20,160 instead
of 20,000. That is a counterexample to a proposed shortcut, **not** an
observed Transit loop.

## Proposed contract

1. **Vocabulary.** Distinguish signed tick positions, frame positions and
   displacements in either unit. A frame counts once across channels.
   Start at 960 ticks per quarter for the two demonstrated clients. Keep
   bar naming, meter, swing, file PPQ and physical timecode separate.
   An initial qualification envelope is integral rates 8,000–768,000 Hz,
   finite binary64 tempo 5–1000 inclusive and positions within ±2^40
   frames. These are the studied application limits. Check input and result
   ranges explicitly. Reject invalid tempo, nonfinite coordinates and
   overflow. Do not turn failures into a real position by clamping.
2. **One scale.** For rate R and tempo B, use the exact positive ratio
   a = R / (16 B) frames per tick. With exact anchor (t0, s0),
   F(t) = s0 + (t − t0) a and G(s) = t0 + (s − s0) / a.
   Accept a positive ratio whose meaning the caller supplies. For a
   binary64 source, interpret its bits exactly. An exact decimal or an
   integer microsecond period should retain its stated value. See the
   [tempo representation study](musical-time-precision.md) for the
   legacy input comparison. For single-scale integer inputs the binary64
   denominator of B is at most 2^50 here. Even the unreduced product
   2^41 × 768,000 × 2^50 fits signed 128 bits. This is a feasibility
   bound for bounded integer displacements, no promise for arbitrary
   fractional anchors, unrestricted i64 inputs or sums of many ratios.
3. **Placement (confirmed).** Evaluate the absolute coordinate, then round
   once to nearest with exact halves away from zero in both directions.
   Preserve the intent of `to_samples` in `time/src/lib.rs` even when
   intermediate binary64 arithmetic lost an exact tie. Thus +4062.5
   becomes +4063 and −4062.5 becomes −4063. The DAW adapter's NaN-to-zero
   and saturation behavior is separate from the proposed checked inputs.
   The rule is symmetric about zero. At ties it rounds outward, so
   placement is not translation invariant across zero. In the DAW's negative
   pre-count zone, moving −0.5 by one frame gives +0.5. Placement moves
   from −1 to +1. Moving the already placed −1 by one gives 0. Keep the
   unrounded musical position when moving material and round the final
   coordinate. For contiguous integer spans subtract the same quantized
   endpoints so lengths telescope. Never chain rounded increments.
4. **Ordering.** Floor means greatest integer no later than the exact
   coordinate. Ceiling means least integer no earlier, including negatives
   (−2.5 maps to −3 and −2 respectively). A change at tick k is due
   on integer frame n exactly when F(k) ≤ n, equivalently ceil(F(k)) ≤ n
   or k ≤ floor(G(n)). First tick at or after frame n is ceil(G(n)).
   A search over already placed notes instead compares their rounded
   frames. State explicitly which set is being searched. Use exact
   comparisons or certified bounds with an exact fallback for ambiguous
   cases. Never decide from a rounded fractional display or epsilon.
5. **Composition obligations for callers.** Join positive constant rates
   continuously at their unrounded endpoints. Extend the first segment
   before zero. Own [start, next) in both coordinates, using the new rate
   at equality. The old endpoint and new origin must denote the same
   position. Splitting a constant segment must be invisible. Derive
   split and state from the same crossing predicate. For a block [p,q)
   consume changes due at p, split only inside, leave q to the next block.
   Preserve source tick order for crossings on one frame. The caller
   resolves simultaneous events, including note priority and replacement.
   Host partitioning must not change the state seen at any frame.
6. **Precision.** Exact real F and G are strictly increasing inverses.
   Integer projections must be monotone, allowing collisions. For a
   fractional binary64 view target correctly rounded nearest-even from
   the exact value, canonical positive zero for mathematical zero. This
   is a presentation precision target, separate from integer ties. Do
   not promise exact inversion through that view. Prove feasibility
   separately before exposing fractional entry points. No public
   fractional type or general map arithmetic is proposed for the first slice.

### Round trips

For a zero-anchored constant a, nearest frame has error at most 1/2 frame.
Back through the **unrounded** inverse, that is at most 1/(2a) ticks.
Thus an integer tick survives nearest → nearest if a > 1. Symmetrically,
an integer frame survives if a < 1, with intermediate error at most a/2
frames. At a = 1 with aligned integer origins both are identities.
For a continuous map the strict guarantees extend when **every** slope
traversed satisfies the corresponding strict inequality. A half-unit
anchor shift at unit slope can break the equality case.

At 48 kHz and 120 BPM, sample 1 → tick 0 → sample 0 is expected.
At 8 kHz and 1000 BPM, ticks 1 and 2 both land at sample 1, which
returns tick 2. Tick −1 similarly returns −2. Keep the original coordinate
or an exact residual when identity matters. Repeated retiming of stored
whole positions across different maps has no general lossless guarantee.

## Reproduction and decision gates

Windows x86-64 MSVC, Rust 1.90.0 and 1.99.1, release, default features.
In a temporary package use the unchanged five time source modules at
the revision above, serde 1.0.229 (derive, rc) and thiserror 2.0.21.
Run a separate probe with each toolchain using
`cargo run --offline --locked --release --bin NAME`. Both produced the
same observations. The [positive tie script](../../tools/tempo_boundaries.py)
also runs independently with `python tools/tempo_boundaries.py`.

- For each rate, BPM and positive index i above, compare tick_to_samples
  to integer nearest of iR/(16B) and samples_to_ticks to integer nearest
  of 16Bi/R. For positive p/q use quotient plus one if twice the remainder
  is at least q. Count equality separately. Check the composed tick return.
- When iR divides evenly by 16B let n be the quotient. Set tempo at i
  to 120 on a fresh constant map. Compare render_span(n−1, 3, rate)
  with 1. On a late split check floor(render_ticks(n, rate)) ≥ i.
  For the block example compare four-frame spans starting at n−1 and n
  and apply tempo_at_tick to each floored render tick. For meter use
  set_meter(3840, 3, 4) alone and inspect meter_at_tick and bar_beat_at_tick.
- For each stress origin insert alternating tempo events in order at
  ticks origin_tick + j for 0 ≤ j < N. Read tick_to_samples_f and
  tick_to_samples at origin_tick + N. Subtract origin_frame + 275N/12.
  The three chosen N give integral, exactly representable endpoints.

**Before extracting**, confirm the single-rate scope and resource limits.
Require independent quotient/remainder fixtures for
positive and negative ties, immediate neighbors, exact joins, collisions,
rate extremes and overflow. Exercise split invariance, translated origins
and changing slopes. Verify native targets under the
[numerical contract](numerics.md). A bounded single-rate solution alone
cannot certify arbitrary segment sums. Keep multi-rate adoption blocked
until the application has bounded or exact anchor arithmetic and a tested
real-time cost budget.

## Downstream acceptance

Both ordering defects discard information about which side of an
integer an exact value occupies. At tick 53 the product is just above
an integer, so a ceiling delays a change. At tick 19 the product is
just below an integer, so a strict comparison skips an eligible tick.
Compare the exact position and boundary directly in both directions.
Correcting nearest rounding alone cannot fix either consumer.

Keep DAW issues **#862** (tempo and meter) and **#863** (punch restore)
open as integration gates. The DAW team independently reproduced the
same five failing assertions and two passing controls at c9959eae.
Retain that baseline. Require every case and control to pass through
the actual consumers after integration. Defer separate DAW fixes unless
integration is materially delayed or urgency increases.

- Feed the mixer a tempo change at tick 53 as above. At all four
  alignments of a four-frame block, the processor must receive 120 BPM
  at frame 1000. Baseline for starts 1000, 999, 998, 997 was 120, 159,
  159, 159. Keep the 100 BPM control, quarter-note and meter cases.
- Merge a take into an old clip with no pedal event. Press sustain in
  the take. At punch exit check both the stored release tick and the
  instrument's event frame and state. At 114 BPM end 500 requires tick
  19 and frame 500. End 501 requires tick 20 and frame 526. At 120 BPM
  end 500 requires tick 20 and frame 500. The last two controls passed
  at block sizes 64, 1 and 127. The original case failed at size 64
  before reaching the other two sizes.

**Before adoption**, extend mixer partition tests to click and MIDI offsets,
meter and punch edges, edits, saved project replay and re-anchors against
the approved semantics. Compare old and proposed outcomes explicitly.
Retain stored sample positions. Decide project migration in Transit.
Clock authority, transport state, sync tolerance, chase, loop behavior,
block scheduling and persistence stay there. Targeted DAW tests ran
in temporary archives on Windows x86-64 MSVC, Rust 1.99.1, test profile
with debug info disabled, default features. No production changes, full
DAW suite, hardware trials, native ARM runs or new package in this review.
