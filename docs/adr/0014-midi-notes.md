# 0014 · MIDI note text

[Transit ADR 0051](https://github.com/transit-audio/transit/blob/c9959eae958fda25207facde59f2d5506c92405d/docs/adr/0051-note-names-one-namer-and-a-middle-c-preference.md)
specifies two octave conventions. The engine accepts chord roots, the
model prints pad assignments and MIDI Learn accepts names or numbers.
These consumers need the same spelling rules with different policies.

Under [0001](0001-domains.md) and [0002](0002-dependencies.md) add
the MIDI domain and a single standalone package, transit-midi-notes.
It has no production, optional, build, test or transitive dependencies.
Extend [0007](0007-source-credit.md) with the local contract and project
licenses. Implement and test from the [spelling rules](../../crates/midi/notes/docs/adr/0001-contract.md).
No imported sources, tables or fixtures.

An application MIDI dependency would couple text to sequences, serde and
editing. A global convention would make saved file labels depend on user
preferences. Return a display value and leave allocation and preferences
with the caller. Before any cutover, compare both conventions and malformed
input, preserving caller-specific ranges and file rules. Follow [0013](0013-pinned-adoption.md)
after PCM qualification. Revisit if another consumer needs a different
grammar. No publication or application change.
