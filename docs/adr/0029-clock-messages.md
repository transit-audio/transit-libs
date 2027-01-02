# 0029 · Clock messages and source counts

Accepted. Two independent modules of transit-midi-clock. No new dependency.
[0027](0027-clock-cadence.md) alone estimates time. Counting a received
pulse does not require a usable timestamp or a fitted rate.

The [causal timing amendment](../../crates/midi/clock/docs/adr/0003-causal.md)
excludes a stamp later than its own receipt from cadence and phase.

## Wire boundary

Decode one complete MIDI 1 message. F8 Clock, FA Start, FB Continue and
FC Stop occupy one byte each. F2 low high carries two seven-bit bytes,
low first. Require exactly those lengths and validate both data bytes.
Distinguish empty, wrong length, invalid data with offset and unrelated
status. Reject a data byte as status. Encode into a three-byte value with
explicit used length. No padding on the wire. A stream parser upstream
separates interleaved realtime messages. No running status or SysEx here.

Song position p is in 0..=16383. Its exact addresses are 6p pulses and
240p ticks at 960 ticks per quarter. The inverse requires divisibility
and range. No floor, saturation or wrapping. The scheduling caller orders
coincident messages.

## Ordering and source facts

Framing stays upstream. Deliver an interleaved realtime byte before
the message it interrupts. Never complete a cut message in a later
callback. Report a cut or aborted F2 as possible transport loss. FE, FF, F1, F3
and F6 are unrelated and alone cannot signal loss.

One generation and one ordinal space per source. Reopen supplies a
fresh generation and no ordinal. Every external message or explicit
unknown loss has a strictly increasing u64 input ordinal. Expiry is a
derived edge without an ordinal. Clock serials start at one, include
known omissions and increase even on timestamp rollback. Every control
carries the latest serial including omissions at receipt (zero before
any pulse), or explicitly unknown. A known watermark cannot decrease,
and the next observed Clock must exceed it. Return foreign generation,
same generation on reopen, input order, serial order, watermark conflict
or exhausted unchanged. Accept the last representable value once.
Freshness beyond the current generation is a caller obligation.

Use one combined transition. Validate both inputs first. Process any
due expiry, reduce the message, then feed each accepted Clock once
to [0027](0027-clock-cadence.md) with the same generation and serial.
Unknown loss breaks cadence too. Reopen resets both. A Start or an
effective Continue matching a silent Stop breaks the fit as specified in the
[0027 amendment](0027-clock-cadence.md). Count placement and expiry
ordering stay unchanged. The deadline follows the newly admitted period,
using the last admission while withheld or 12 seconds before any admission.
The stall instant, suspension and resumed flag can therefore change.
Other controls do not reset the fit. A rejected stamp still advances the count.
Only pair a serial with the last accepted stamp when it belongs to
that stamp. After rollback, suppress the phase pair until the next
accepted arrival, even across a break. Never infer it from a control
watermark.

Drain through the queried instant before polling. Order the first
expired instant (last Clock receipt + floor(24p/q) + 1 ns) before all events
at that instant, preserving input order among events. Compare by age,
never wrap the sum. Use a monotonic receipt timeline separate from a
possibly bad stamp. A past deadline discovered on arrival is processed
before that arrival. Consume once per arrival origin, including idle
and pending-only cases. Poll timing must not change the sequence.
Repeated polling has no effect. Every accepted Clock resets the receipt
origin and latch even on timestamp rollback. Only the last admitted
period comes from cadence (500 ms before admission). Reopen supplies
the outgoing timeline's final receipt instant. Reject a regression
before any change, deliver due stall then retirement, then reset time.

## Transition results

Return the event's action or explicit unchanged reason and any prior
expiry action. For each retirement return generation, identity, opening
intent ordinal, kind, base serial, final offset and total pulses
(offset + 1), or explicitly unplaced facts. Mark a discontinuity on
possible transport loss or reopen, expose it at the next opening and consume it
there. No stored resume point or application command.

| Input | Action |
| --- | --- |
| Start | Set or replace pending Start. Freeze the active count through the first replacement intent's watermark. Preserve its terminal offset across newer intents. |
| Continue | Set when idle or replace a pending Continue. Ignore when Start is pending or a count is active. |
| Stop | Retire active through its applicable watermark, cancel pending. Stopped Stop reports already stopped. |
| Position | Report ordinal, watermark, target, pending kind and active identity if present, otherwise idle. Retain the latest position fact since retirement. Never apply it. |
| Clock with pending | Retire frozen count first. Open using the pending intent's ordinal and kind and the latest position since the old count ended. Report first observed serial and mark. Consume pending. |
| Clock with active only | Advance at actual serial. If suspended, report resumed after stall once. |
| Idle Clock | Cadence only. |
| Expiry | Suspend an active count once, preserving identity, kind, base and any pending replacement. Return stalled. Idle or pending alone is unchanged. |
| Unknown pulses, transport intact | Break cadence. Preserve active identity, kind and suspension, mark the count and invalidate its base. Preserve position evidence and pending intent. A pending opening is marked with unknown base. |
| Possible transport loss | Break cadence, retire even if suspended, cancel pending, clear position evidence and mark discontinuity. |
| Reopen | Deliver due expiry, retire, discard all prior state and mark discontinuity. |

The caller distinguishes these losses. If unsure, report possible
transport loss. Retirements on loss or reopen have an unplaced end and
no total. A fresh intent after a pulse loss can establish a new base.
The pending-base invalidation belongs only to the intent spanning loss.
Pulse loss marks only the affected count and any intent spanning the
loss. A later fully placed intent opens clean unless a separate transport
loss or reopen still requires a mark. Each report covers only pulses
before its ordinal. Repeat reports while the loss continues.
The host owns rejoining position. Migrate callers to explicit loss
kind and timed reopen.

For a replacement the position interval starts at the first replacement
intent. Stop begins a new interval only on retirement or pending
cancellation. Never carry a running position over a Stop as a new
stopped fact. The immediate position result was already delivered.
The DAW applies positions once and monitoring displays that result.

Identity is generation plus first observed input ordinal. Set base to
intent watermark + 1 on opening. For every placed Clock, offset =
serial minus base. FA at watermark 0 then serial 3 opens at offset 2.
Known gaps are reported even when placed. An unknown watermark can
be inferred only across a gap-free boundary. Otherwise report gap
unplaced and keep absolute offset unknown for the count. Never invent
a base or terminal total. Stop, rejoin, local locate, phase, permission
and take handling remain caller choices.

Publish one coherent observation, 12 cadence words followed by seven
u64 words for latest input ordinal, active identity ordinal, base,
active last serial, active intent ordinal, pending intent ordinal
and flags. Word 18 bits from least significant are 0 ordinal present,
1 next opening marked, 2 phase pair valid, 3 active, 4 active Continue,
5 suspended, 6 active discontinuity, 7 active base unknown, 8 pending,
9 pending Continue, 10 active end unplaced, 11 pending base invalidated.
All higher bits zero.
Generation comes from cadence. Absent fields zero. Return position,
gap and retirement events directly in order. A snapshot cannot recover
missed edges. Fixed storage and work, no allocation or I/O.

## Acceptance

| Message order | Required observation |
| --- | --- |
| FC F2 FB F8 | Continue names stopped position and FB ordinal |
| F2 FA F8 | Start names earlier position, never converts Start to Continue |
| FA F2 F8 | Position reports pending Start, opening names later position |
| FB F2 F8 | Position reports pending Continue, opening names later position |
| running F2 F8 | Position reports current count, Clock advances it |
| running F2 FC | Same immediate result then retirement, no implicit locate |
| FA unknown pulses F8 | Open marked Start without offset |
| FA possible transport loss F8 | No opening, position evidence cleared |
| Running, expiry, unknown pulses, F8 | Resume same identity with no offset |
| Running, silence, reopen | Due stall precedes retirement, no total |

Separate author exhausts all words through length seven over Start,
Continue, Stop, Position, Clock, gapped Clock, both loss kinds, expiry
and reopen. Vary poll schedules, silent stopped masters, pending
replacement, rollbacks, first serial gaps and exhaustion. Kill retire
on expiry, pending cancellation, zeroed opening offset, Continue over
Start, timestamp pairing on rollback and dropped position ordinals.
Exhaust wire and inverse boundaries. Replay consumer tests with each
deliberate difference listed (suspension, omission placement, intent
precedence, application-owned positions and expiry order). Require
recorded controls before migration. Reopen for new framing obligations.

[MIDI Clock 0002](../../crates/midi/clock/docs/adr/0002-receipts.md) amends receipt ordering for explicitly untimed losses only.
