# 0002 · Diagnostic rules and locations

The [file contract](0001-contract.md) needs distinct reports for incomplete
files and events that cross a complete track boundary. A reader must never
borrow bytes from the following chunk to complete an event. Use
`Malformed::TrackOverrun` for the latter and retain `Truncated` for file
extent failures. Consumers should add the new match arm before adoption.
Keep the diagnostic enums closed so exhaustive matches catch changes.
Adding variants requires a breaking version change. Reopen if consumers
need compatible extension. Display text is informational only.

The public variants are the identifiers. The design names map as follows.

| Design rule | Public rule |
| --- | --- |
| InterruptedExclusive | Malformed::Interrupted |
| UnterminatedExclusive | Malformed::Unterminated |
| PrematureExclusiveEnd | Malformed::EmbeddedTerminal |
| ExclusiveDataStatus | Malformed::ExclusiveData |
| UnsupportedFormat | Unsupported::Format |
| UnsupportedSmpteDivision | Unsupported::TimeCode |
| ZeroTempo | Profile::ZeroTempo |
| NotMidiFile | Malformed::NotMidiFile |

An unclosed exclusive can be discovered much later. Keep its opening
status position, ordinal and tick in constant space and report them together.
Reporting only the detection position would attribute the problem to an
unrelated end marker. During delta decoding and before event admission,
report the last reached tick (initially zero). Only advance after a valid
delta. See each variant for its location. Regression cases cover both
termination paths, event limits, malformed deltas and both extent failures.

RP-001, SMPTE Offset (PDF pp. 11–12), recommends early placement but
requires storage with the tempo map in format 1. Accept a late offset
in track zero. Refuse one in a subsequent track.
