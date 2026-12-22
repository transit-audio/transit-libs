# 0001 · Spelling and range

A number has no inherent octave label. The caller specifies whether
note 60 is C3 or C4. Format 0 through 127 with uppercase letters,
ASCII sharps and a decimal octave. Reject larger numbers. A display
value allows writing directly to an existing formatter without a heap.

After trimming surrounding whitespace, accept A through G in either
ASCII case, then at most one of #, ♯, lowercase b or ♭. An explicit
octave uses ASCII digits with optional leading minus. Leading zeros
are allowed. Use the supplied octave only when the whole octave is
absent. Apply the accidental after selecting the letter's octave, then
check the final note range. Reject extra characters and overflow.

Only the number-enabled parser accepts unsigned ASCII decimal note
numbers, including leading zeros. Keep that choice explicit so chord
entry cannot interpret a bare number as a note. Test all notes, both
conventions, octave transitions, malformed text and extreme defaults.
Revisit for new conventions or accidentals. No tuning, file decoding,
serialization, preferences or global state. [0002](0002-naming.md) adds
fixed do and German names and flat spelling as explicit choices.

Drum and percussion names stay outside this package. A pitch name
depends on the note number, middle C convention, naming system and
spelling. A drum label also needs a kit map and channel context.
For example, note 36 prints as C1 or C2 in English but can trigger
a bass drum in a percussion kit. Kit maps are lookup data with their
own sources and credit. They would form a separate package under the
[repository rules](../../../../../AGENTS.md), which first require an
independent consumer. None is planned. Do not reopen this record to
add drum names.
