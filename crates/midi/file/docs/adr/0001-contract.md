# 0001 · Standard MIDI file contract

[Domain decision](../../../docs/adr/0001-file.md) · initial profile

## Sources

The [MIDI Association SMF specification](https://midi.org/standard-midi-files)
(RP-001 v1.0, 1996-01-04) defines file grammar. The
[MIDI 1.0 Detailed Specification](https://midi.org/midi-1-0-core-specifications)
(v4.2.1) defines channel, data byte and time code conventions. PDF page numbers
below include the cover. No reference recordings or existing parser are required.

## Supported files

Accept bare formats 0 and 1 with positive ticks per quarter. Format 0 has
one track. Format 1 may have one or more. The count must match. A valid
SMPTE division or format 2 is unsupported. Never assume a tempo or merge
independent patterns. Preserve tempo and meter at their actual ticks in
every track. Callers decide how to handle competing declarations.

Validate each chunk against remaining bytes before applying its size ceiling.
Unknown chunks count against work limits. Skip their bounded payloads. Do not
pad chunks. Running status begins empty in each track and resets on meta and
system exclusive events. Preserve release velocity and zero-velocity note-ons
as encoded. Keep escapes opaque and distinguish continuations. A split
exclusive message cannot contain intervening transmittable events (pp. 8–9).

| Rule | Basis |
| --- | --- |
| Deltas and lengths fit four bytes. Reject padded 0–127. Accept redundant groups for larger values within four bytes and report them. | Variable-length quantities, p. 4, explicitly specify the one-byte case. |
| Decode the known prefix, expose extensions and keep unknown meta payloads. | Meta grammar, p. 9 |
| Sequence number and track name occur at tick zero. Sequence number precedes transmittable events. Keep repeated names. | Meta-Events, p. 10 |
| End of Track is required and final. Its declared bytes belong to the event. | pp. 10–11 |
| Preserve raw meter exponents, check key and offset fields, require format 1 offset in track zero. | pp. 11–12 |
| Refuse zero microseconds per quarter. | Profile restriction |

## Bounds and output

Count every event, including opaque events and the end marker. A track has
fewer than 2^32 bytes, events need at least two bytes and each delta is below
2^28. Absolute ticks per track therefore stay below 2^59. Parsing and writing
take linear work and constant auxiliary space. No heap, recursion or I/O.

The canonical writer uses a six-byte header, shortest lengths and deltas,
and running status only for consecutive channel messages with identical
status. It leaves out unknown chunks and header extensions. Preserve event
payloads, ordering and trailing silence. Append an empty end at delta zero
only when the input event list has none. Verify the output by parsing again
and comparing events, then require byte identity on another canonical write.
Reopen this contract if a conforming file fails that round trip.
