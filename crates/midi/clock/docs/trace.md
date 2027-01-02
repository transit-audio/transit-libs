# MIDI Clock source trace v1

Record one source in producer order. Use a shared monotonic epoch in
nanoseconds for receipts and pulse stamps. Preserve both when callbacks
batch messages. Keep a regressing pulse stamp as observed. Never sort by
stamp. Map device time into this epoch before recording. The example does
no clock synchronization. Keep captures private unless cleared for sharing.

The recorder should check that a loss anchor identifies the intended
preceding receipt and flag future-dated stamps beyond known quantization
and clock mapping uncertainty. A valid record can still contain either
problem. Replay preserves the supplied values.

From the workspace root, run this offline tool with a file on standard
input. The older `replay` example takes estimator probes only.

~~~sh
cargo run --quiet --locked -p transit-midi-clock --example source_trace < take.txt
~~~

A complete trace with a position, a stall and a late loss report follows.

~~~text
midi-clock 1 7 12 1250000
0 0 position 1 0 42
0 - start 2 0
0 - clock 3 1
20000001 20000000 clock 4 2
500000002 - poll
500000002 - cut 5 transport 20000001
~~~

## Input

Use printable ASCII, one space between fields and LF or CRLF. The final
terminator is optional. Maximum 256 bytes per record including terminator.
No comments, blank lines, signs, leading zeros or extra fields. Unsigned
decimal u64 unless specified. A syntax error or source refusal stops the
replay with a nonzero exit and a one-based line number on standard error.
Earlier successful rows can already be on standard output.

The first line is `midi-clock 1 generation width floor_ns`. Optionally
append all four trigger fields `residual_ns fraction growth consistency`.
Width is u8. Floor and trigger parameters are u32 and must pass
[the cadence settings checks](../../../../docs/adr/0027-clock-cadence.md).
Omitting the trigger disables it.

Each row starts with the delivery receipt and the original event stamp.
Use `-` for an absent event stamp. The source times expiry by receipt.
A Clock uses the event stamp for cadence when present and the receipt
otherwise. Event stamps on controls and timed losses are preserved for
analysis only. Polls, reopen and untimed losses require `-`.

| Following lines | Meaning |
| --- | --- |
| `receipt event clock ordinal serial` | Serial starts at one and includes known missing Clocks. |
| `receipt event start ordinal mark` | Start. |
| `receipt event continue ordinal mark` | Continue. |
| `receipt event stop ordinal mark` | Stop. |
| `receipt event position ordinal mark value` | Song Position Pointer, 0 through 16,383. |
| `receipt event loss ordinal scope` | Timed loss. |
| `delivery - cut ordinal scope left` | Untimed loss with preceding producer receipt. Delivery records discovery and cannot precede the anchor. |
| `receipt - poll` | Test expiry after draining through that instant. |
| `receipt - reopen generation` | End the outgoing timeline and begin another with the same settings. |

For the first untimed anchor use zero on a reset timeline, or the reopen
instant on a continuous timeline. An untimed loss uses its ordered cut,
never discovery time, to advance the source. A poll can precede discovery.

Ordinals strictly increase within a generation. A mark is the Clock total
at the control boundary or `-` for unknown. Scope is `pulses` when the
transport is intact or `transport` when it may be affected. Supply a fresh
generation on reopen. The source checks only against the current one.
See [ordered messages](../../../../docs/adr/0029-clock-messages.md) and
[untimed losses](adr/0002-receipts.md).

## Replay output

Each line begins with the accepted input, then a space, a vertical bar
and a space. Extract the left side to replay the same inputs. The right
side has space-separated `key=value` fields. Commas separate subfields,
`-` means absent and flags use `true` or `false`. Use the same crate
revision to interpret snapshot words. No Rust debug representation is used.

The header yields the initial snapshot. Each later row gives `at`
(effective receipt), `stall` (instant and identity), `retired` (count),
`action`, `gap` (known omissions since the preceding observed Clock,
zero on non-Clocks), then the snapshot. Read stall before retirement
before action. A poll without a stall emits no source fact.

* Intent fields are ordinal, start or continue, watermark.
* Count fields are generation, identity, three intent fields, base,
  last serial, end unplaced, discontinuity, suspended, offset and total.
* Position fields are value, ordinal, mark, pending kind and active identity.
* `pending` adds an intent. `opened` adds a count then a position or
  `-`. `advanced` adds a count and resumed flag. `position` adds a
  position. The other actions are `idle`, `ignored-continue`,
  `already-stopped`, `stopped`, `lost-pulses`, `lost-transport`,
  `reopened` and the replay marker `poll`.

The snapshot gives `choice` (current plus period numerator and denominator
in ns, held plus the same pair and admission time, or absent), `phase`
(paired serial and stamp), `tied`, `rollback`, `short`, `truncated`,
`quarantine` (clean count when quarantined), and `words` (all 19
`Source::words` values). The query uses the effective receipt, or zero
on the initial and reopened timelines. Cadence flags can persist across
controls. Count pulse diagnostics only on Clock rows. The words are an
observation, not enough to restore a running estimator.

See [synthetic cases and findings](characterization.md).

See [capture scoring](capture.md) for delivery groups, optional
reference times, diagnostics and comparison across profiles.
