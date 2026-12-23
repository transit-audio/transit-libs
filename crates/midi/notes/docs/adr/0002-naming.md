# 0002 · Naming systems and flat spelling

[0001](0001-contract.md) prints and reads English letters with sharps.
Much of the world names the same notes Do Re Mi, and German usage calls
B natural H and B flat B. A display that follows a key needs flats.
These are vocabularies for the same 128 numbers, so they belong here.
The maintainer asked for them for localized note display. No consumer
adopts them in this change.

Add three naming systems and two spellings as explicit caller choices.
English keeps the existing letters. Fixed do uses Do Re Mi Fa Sol La Si
with Do always C. German uses C D E F G A H. Sharps print C#, Do# and
Cis. Flats print Db, Reb and Des, with Es, As and B for the lowered E,
A and H. Printed names never cross an octave, so no C flat or B sharp.
Octaves stay decimal under the same middle C choice.

Read a name only in the system the caller selects. B4 is note 71 in
English and note 70 in German, so guessing the system from the text
would silently change notes. Fixed do reads its syllables in either
ASCII case, accepts Ré with é or É, and takes the same # ♯ b ♭ as
English. German reads a letter and an optional is or es suffix in
either case. It accepts Es, As and B. It rejects #, ♯, b, ♭, Hes, Bes,
Bis, Ees and Aes. English still rejects syllables, H and suffixes. One
accidental at most in every system. As with B# and Cb in English, the
readers accept Si#, Dob, His, Ces, Eis and Fes and apply the accidental
after choosing the octave. Octave, default, whitespace and range rules
carry over from 0001 unchanged.

Existing functions keep their signatures and results. The display value
gains a method that selects naming and spelling. Two parsers take the
naming as an argument, and the original two call them with English.
Callers need no migration. Two display values now compare equal only
when their naming and spelling also match. The alternatives were a
separate package, which would duplicate the octave and range rules, a
global setting, which 0001 excludes, and detecting the system, which is
ambiguous for B.

Both choices are non-exhaustive enums. A later system or spelling is
then an addition, not a breaking change, and callers that match on them
must keep a wildcard arm.

Test every note in both conventions, all three systems and both
spellings. Each printed name must read back as the same note in its own
system. Test case variants, accented Ré, names another system owns and
range limits at both ends. All pass on the commit that adds this record.

Not included: movable do and scale degrees, which need a key. Ti, Ut and
other regional syllables. Helmholtz and other octave marks. Double
accidentals and the natural sign. Unicode accidentals on output. Key
signatures or any choice of spelling from context. Reopen for a consumer
that needs one of these, or for a fourth naming system.
