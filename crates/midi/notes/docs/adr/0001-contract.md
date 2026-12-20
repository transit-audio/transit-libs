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
drum names, serialization, preferences or global state.
