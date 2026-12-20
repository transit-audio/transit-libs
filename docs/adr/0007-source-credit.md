# 0007 · Source credit in distributed archives

Extends [release verification](0003-releases.md) and supersedes the public
capture retention rule in [0005](0005-extraction.md).

## Context and decision

A repository notice can describe software and assets outside a package.
Trace the files that ship, including tests, generators and reference data.
Record the source revisions, changes and dependency licenses in the
[source record](../../ATTRIBUTION.md). Keep the applicable licenses and
notices with each package. If the evidence is incomplete, preserve the
notice and block distribution until the review is complete.

Keep original source captures and their notices in the private audit archive.
Publish source paths, revisions, hashes and reproduction instructions. For
these four packages, check the project license pair, notice and source link
in the checkout and unpacked archives. Reject missing or changed credits.
Review new material before changing the expected inventory.

[0009](0009-timecode.md) adds an independent package. Check its local
contract link and project licenses without claiming an application import.
[0010](0010-audio-primitives.md) applies that rule to three independent audio packages.
[0012](0012-pcm.md) applies it to PCM.
[0014](0014-midi-notes.md) and [0015](0015-sample-peak.md) apply it to MIDI note text and sample peak.

## Consequences and alternatives

A full application archive would redistribute unrelated files. A hash alone
would lose the evidence needed to review the original. Keeping both a private
capture and a public manifest allows routine checks without an application
checkout. Reproducing the original import requires access to the pinned source.

Reopen for changes to provenance, dependencies or distribution contents.
This decision does not authorize publication.

[0016](0016-musical-time.md) records independent musical-time development under the shared notices.
